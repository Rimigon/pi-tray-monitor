import { test } from "node:test";
import assert from "node:assert/strict";
import { mockHub } from "./hub-mock.ts";

// Тестируем чистую функцию маппинга, экспортируемую из расширения
import { describeStatus } from "../pi-tray-reporter.ts";

test("agent_end -> idle/done", () => {
  assert.equal(describeStatus({ type: "agent_end" }).status, "idle");
});
test("tool_call questionnaire -> needs-you", () => {
  assert.equal(describeStatus({ type: "tool_call", toolName: "questionnaire" }).status, "needs-you");
});
test("tool_result isError -> error", () => {
  assert.equal(describeStatus({ type: "tool_result", isError: true }).status, "error");
});