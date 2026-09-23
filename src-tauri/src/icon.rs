// Генератор трей-иконки «на лету». Зависит только от крейта `image` (png).
//
// Иконка = сегментированное цветное кольцо (по дуге на каждую сессию, цвет =
// статус этой сессии) + тёмный центральный диск с числом сессий. Так в трее
// видно не только «сколько», но и «кто чем занят»: напр. 2 сессии — одна
// работает (синяя дуга), одна ждёт (зелёная дуга), центр «2».

use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;
use std::sync::Mutex;

static LAST_PNG: Mutex<Option<Vec<u8>>> = Mutex::new(None);

const W: u32 = 64;
const H: u32 = 64;
const CX: i32 = 32;
const CY: i32 = 32;
const RO: i32 = 30; // внешний радиус кольца
const RI: i32 = 20; // внутренний радиус кольца (радиус центрального диска)

// Палитра статусов (RGBA). Высококонтрастная: «простой» — серый (тишина),
// «работает» — насыщенный синий, «нужен ответ» — оранжевый, «ошибка» — красный,
// «готово» — зелёный. Серый idle чётко отделён от синего working.
fn status_color(status: &str) -> [u8; 4] {
    match status {
        "error" => [220, 38, 38, 255],     // #dc2626
        "needs-you" => [234, 88, 12, 255], // #ea580c
        "working" => [37, 99, 235, 255],   // #2563eb
        "idle" => [100, 116, 139, 255],    // #64748b (slate)
        "done" => [22, 163, 74, 255],      // #16a34a
        _ => [148, 163, 184, 255],         // calm #94a3b8
    }
}

const CALM: [u8; 4] = [148, 163, 184, 255]; // серый (нет сессий)
const CENTER: [u8; 4] = [17, 24, 39, 255]; // тёмный центральный диск
const WHITE: [u8; 4] = [255, 255, 255, 255];
const SEP: [u8; 4] = [17, 24, 39, 255]; // тёмный разделитель между дугами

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

fn draw_digit(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    digit: u8,
    ox: i32,
    oy: i32,
    cell: i32,
    color: [u8; 4],
) {
    let pat = &DIGITS[(digit as usize).min(9)];
    for (row, bits) in pat.iter().enumerate() {
        let bits = *bits;
        for col in 0..3 {
            if (bits >> (2 - col)) & 1 == 1 {
                let x0 = ox + col * cell;
                let y0 = oy + row as i32 * cell;
                for dy in 0..cell {
                    for dx in 0..cell {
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

fn put(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, x: i32, y: i32, c: [u8; 4]) {
    if x >= 0 && x < W as i32 && y >= 0 && y < H as i32 {
        img.put_pixel(x as u32, y as u32, Rgba(c));
    }
}

/// Рендерит иконку по списку статусов сессий.
/// 0 сессий — серый кружок без числа. Иначе — сегментированное кольцо + центр «N».
///
/// При большом числе сессий дуги становятся уже пикселя и превращаются в
/// шум — поэтому показываем максимум `MAX_SEGMENTS` первых статусов (по
/// приоритету: ошибка/нужен-ответ/работает), остальные схлопываем в одну
/// серую дугу «остальные». Число в центре остаётся реальным (до 99).
const MAX_SEGMENTS: usize = 20;
pub fn render_icon(statuses: &[String]) -> Vec<u8> {
    let mut img = ImageBuffer::new(W, H);
    let n = statuses.len();

    // Сжать длинный список до MAX_SEGMENTS: берём первые MAX_SEGMENTS-1
    // статусов, остаток схлопываем в один «прочие» (серый calm-цвет).
    let shown: Vec<String> = if n <= MAX_SEGMENTS {
        statuses.to_vec()
    } else {
        let mut v: Vec<String> = statuses[..MAX_SEGMENTS - 1].to_vec();
        v.push("calm".to_string());
        v
    };
    let seg_count = shown.len();

    if n == 0 {
        // Спокойно: сплошной серый кружок + лёгкая обводка.
        for y in 0..H {
            for x in 0..W {
                let dx = x as i32 - CX;
                let dy = y as i32 - CY;
                let d2 = dx * dx + dy * dy;
                if d2 <= RO * RO {
                    put(&mut img, x as i32, y as i32, CALM);
                } else if d2 <= (RO + 1) * (RO + 1) {
                    put(&mut img, x as i32, y as i32, [255, 255, 255, 70]);
                }
            }
        }
    } else {
        // Кольцо: для каждого пикселя в [RI, RO] определяем дугу по углу.
        let seg = 2.0 * std::f32::consts::PI / (seg_count as f32);
        for y in 0..H {
            for x in 0..W {
                let dx = x as i32 - CX;
                let dy = y as i32 - CY;
                let d2 = (dx * dx + dy * dy) as f32;
                let ro2 = (RO * RO) as f32;
                let ri2 = (RI * RI) as f32;
                if d2 <= ro2 && d2 >= ri2 {
                    let mut a = (dy as f32).atan2(dx as f32); // [-π, π]
                    if a < 0.0 {
                        a += 2.0 * std::f32::consts::PI;
                    }
                    let f = a / seg;
                    // Тёмный разделитель на границах дуг (только когда сессий > 1),
                    // чтобы соседние сегменты чётко читались.
                    let frac = f - f.floor();
                    if seg_count > 1 && !(0.07..=0.93).contains(&frac) {
                        put(&mut img, x as i32, y as i32, SEP);
                    } else {
                        let idx = (f as usize).min(seg_count - 1);
                        let c = status_color(&shown[idx]);
                        put(&mut img, x as i32, y as i32, c);
                    }
                } else if d2 > ro2 && d2 <= (RO as f32 + 1.0) * (RO as f32 + 1.0) {
                    // светлая обводка
                    put(&mut img, x as i32, y as i32, [255, 255, 255, 70]);
                } else if d2 <= ri2 {
                    // тёмный центральный диск
                    put(&mut img, x as i32, y as i32, CENTER);
                }
            }
        }

        // Число в центре (до 2 цифр).
        let count = if n > 99 { 99 } else { n };
        let s = count.to_string();
        let cell = 5; // цифра 15×25, две цифры ~34 — помещаются в диск диаметром 40
        let dw = 3 * cell;
        let dh = 5 * cell;
        let gap = 2;
        let total_w = s.len() as i32 * dw + (s.len() as i32 - 1) * gap;
        let mut ox = (W as i32 - total_w) / 2;
        let oy = (H as i32 - dh) / 2;
        for b in s.bytes() {
            draw_digit(&mut img, b - b'0', ox, oy, cell, WHITE);
            ox += dw + gap;
        }
    }

    let mut buf = Cursor::new(Vec::new());
    let encoded = DynamicImage::from(img)
        .write_to(&mut buf, ImageFormat::Png)
        .is_ok();
    let bytes = buf.into_inner();
    if encoded && !bytes.is_empty() {
        // Запоминаем последний успешный рендер: при редкой ошибке PNG-encode
        // вернём его, а не пустой Vec (трей показал бы пустую иконку).
        if let Ok(mut slot) = LAST_PNG.lock() {
            *slot = Some(bytes.clone());
        }
        bytes
    } else if let Ok(slot) = LAST_PNG.lock() {
        slot.clone().unwrap_or_default()
    } else {
        Vec::new()
    }
}
#[cfg(test)]
mod tests {
    use super::render_icon;

    fn is_png(b: &[u8]) -> bool {
        b.len() > 8 && &b[0..8] == b"\x89PNG\r\n\x1a\n"
    }

    #[test]
    fn renders_for_zero_one_two_five_many() {
        assert!(is_png(&render_icon(&[])));
        assert!(is_png(&render_icon(&["working".into()])));
        assert!(is_png(&render_icon(&["working".into(), "idle".into()])));
        assert!(is_png(&render_icon(&[
            "working".into(),
            "idle".into(),
            "needs-you".into(),
            "error".into(),
            "done".into()
        ])));
        // много — не падает, ограничивается «99»
        let many: Vec<String> = (0..120).map(|_| "working".into()).collect();
        assert!(is_png(&render_icon(&many)));
    }

    #[test]
    fn nonempty_output_differs_for_mix() {
        let one = render_icon(&["working".into()]);
        let two = render_icon(&["working".into(), "idle".into()]);
        assert!(one.len() > 100 && two.len() > 100);
        // две разные композиции должны отличаться байтами
        assert_ne!(one, two);
    }

    #[test]
    fn render_icon_is_deterministic_snapshot() {
        // Одинаковый набор статусов -> идентичные байты (snapshot-стабильность).
        let a = render_icon(&["working".into(), "needs-you".into(), "error".into()]);
        let b = render_icon(&["working".into(), "needs-you".into(), "error".into()]);
        assert!(a.len() > 100);
        assert_eq!(a, b, "render_icon должен быть детерминированным");
        // Порядок статусов меняет композицию дуг -> разные байты.
        let c = render_icon(&["error".into(), "needs-you".into(), "working".into()]);
        assert_ne!(a, c);
    }
}
