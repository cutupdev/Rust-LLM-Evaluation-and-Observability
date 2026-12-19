const test = require("node:test");
const assert = require("node:assert/strict");

test("dashboard api base url fallback", () => {
  const api = process.env.NEXT_PUBLIC_API_BASE_URL ?? "http://127.0.0.1:8080";
  assert.equal(api.startsWith("http"), true);
});
