import { test } from "node:test";
import assert from "node:assert/strict";

// Тестируем чистую функцию маппинга и логику порта, экспортируемые из расширения
import { describeStatus, port } from "../pi-tray-reporter.ts";

test("agent_end -> idle/done", () => {
	assert.equal(describeStatus({ type: "agent_end" }).status, "idle");
});
test("tool_call questionnaire -> needs-you", () => {
	assert.equal(
		describeStatus({ type: "tool_call", toolName: "questionnaire" }).status,
		"needs-you",
	);
});
test("tool_result isError -> error", () => {
	assert.equal(
		describeStatus({ type: "tool_result", isError: true }).status,
		"error",
	);
});
test("tool_result ok -> working", () => {
	assert.equal(
		describeStatus({ type: "tool_result", isError: false }).status,
		"working",
	);
});
test("agent_start -> working", () => {
	assert.equal(describeStatus({ type: "agent_start" }).status, "working");
});
test("session_compact -> working с detail", () => {
	const r = describeStatus({ type: "session_compact" });
	assert.equal(r.status, "working");
	assert.equal(r.detail, "компактизация");
});
test("неизвестное событие -> working", () => {
	assert.equal(describeStatus({ type: "something_new" }).status, "working");
});

test("port() по умолчанию 48217", () => {
	delete process.env.PI_TRAY_PORT;
	assert.equal(port(), 48217);
});
test("port() читает PI_TRAY_PORT", () => {
	process.env.PI_TRAY_PORT = "51234";
	assert.equal(port(), 51234);
	delete process.env.PI_TRAY_PORT;
});
test("port() игнорирует нечисловой env", () => {
	process.env.PI_TRAY_PORT = "not-a-port";
	assert.equal(port(), 48217);
	delete process.env.PI_TRAY_PORT;
});
