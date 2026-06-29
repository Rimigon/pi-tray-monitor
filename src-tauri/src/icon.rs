// Генератор трей-иконки «на лету»: кружок цвета приоритета + число активных
// сессий поверх. Зависит только от крейта `image` (png). Никаких файлов на диске.

use image::{DynamicImage, ImageBuffer, Rgba, ImageFormat};
use std::io::Cursor;

const W: u32 = 64;
const H: u32 = 64;
const CX: i32 = 32;
const CY: i32 = 32;
const R: i32 = 30;

// Палитра статусов (RGBA).
fn status_color(priority: &str) -> [u8; 4] {
    match priority {
        "error" => [197, 48, 48, 255],     // #c53030
        "needs-you" => [205, 97, 51, 255],  // #cd6133
        "working" => [43, 108, 176, 255],  // #2b6cb0
        "idle" => [47, 133, 90, 255],      // #2f855a
        "calm" => [130, 138, 150, 255],    // серый
        _ => [130, 138, 150, 255],
    }
}

// 3×5 шрифт для цифр (каждая строка — 3 бита).
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111], // 0
    [0b010, 0b110, 0b010, 0b010, 0b111], // 1
    [0b111, 0b001, 0b111, 0b100, 0b111], // 2
    [0b111, 0b001, 0b111, 0b001, 0b111], // 3
    [0b101, 0b101, 0b111, 0b001, 0b001], // 4
    [0b111, 0b100, 0b111, 0b001, 0b111], // 5
    [0b111, 0b100, 0b111, 0b101, 0b111], // 6
    [0b111, 0b001, 0b010, 0b010, 0b010], // 7
    [0b111, 0b101, 0b111, 0b101, 0b111], // 8
    [0b111, 0b101, 0b111, 0b001, 0b111], // 9
];

const CELL: u32 = 8; // размер «пикселя» цифры
const DW: u32 = 3 * CELL; // ширина одной цифры = 24
const DH: u32 = 5 * CELL; // высота = 40
const GAP: u32 = 4; // промежуток между цифрами

fn draw_digit(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, digit: u8, ox: i32, oy: i32, color: [u8; 4]) {
    let pat = &DIGITS[(digit as usize).min(9)];
    for row in 0..5 {
        let bits = pat[row];
        for col in 0..3 {
            if (bits >> (2 - col)) & 1 == 1 {
                let x0 = ox + col * CELL as i32;
                let y0 = oy + row as i32 * CELL as i32;
                for dy in 0..CELL as i32 {
                    for dx in 0..CELL as i32 {
                        let x = x0 + dx;
                        let y = y0 + dy;
                        if x >= 0 && x < W as i32 && y >= 0 && y < H as i32 {
                            img.put_pixel(x as u32, y as u32, Rgba(color));
                        }
                    }
                }
            }
        }
    }
}

/// Рендерит иконку: кружок цвета приоритета + число сессий (до 2 цифр).
/// При count == 0 — серый кружок без числа.
pub fn render_icon(priority: &str, count: usize) -> Vec<u8> {
    let bg = status_color(priority);
    let mut img = ImageBuffer::new(W, H);

    // Кружок фона.
    for y in 0..H {
        for x in 0..W {
            let dx = x as i32 - CX;
            let dy = y as i32 - CY;
            if dx * dx + dy * dy <= R * R {
                img.put_pixel(x, y, Rgba(bg));
            }
        }
    }

    // Тонкая светлая обводка для читаемости на светлой панели задач.
    for y in 0..H {
        for x in 0..W {
            let dx = x as i32 - CX;
            let dy = y as i32 - CY;
            let d2 = dx * dx + dy * dy;
            if d2 > R * R && d2 <= (R + 1) * (R + 1) {
                img.put_pixel(x, y, Rgba([255, 255, 255, 70]));
            }
        }
    }

    // Число.
    let white = [255u8, 255, 255, 255];
    if count > 0 {
        let s = if count > 99 { "99".to_string() } else { count.to_string() };
        let digits: Vec<u8> = s.bytes().map(|b| b - b'0').collect();
        let total_w = digits.len() as u32 * DW + (digits.len() as u32 - 1) * GAP;
        let mut ox = ((W as i32) - (total_w as i32)) / 2;
        let oy = ((H as i32) - (DH as i32)) / 2;
        for d in digits {
            draw_digit(&mut img, d, ox, oy, white);
            ox += DW as i32 + GAP as i32;
        }
    }

    // Кодирование в PNG.
    let mut buf = Cursor::new(Vec::new());
    let _ = DynamicImage::from(img).write_to(&mut buf, ImageFormat::Png);
    buf.into_inner()
}