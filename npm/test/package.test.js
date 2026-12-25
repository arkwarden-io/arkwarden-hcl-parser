// SPDX-License-Identifier: Apache-2.0
"use strict";

const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { readFileSync } = require("node:fs");
const path = require("node:path");
const { test } = require("node:test");

const root = path.join(__dirname, "..");

test("the packed package carries the notices of the crates compiled into the module", () => {
  const [{ files }] = JSON.parse(execFileSync("npm", ["pack", "--dry-run", "--json"], { cwd: root, encoding: "utf8" }));
  assert.ok(files.some((file) => file.path === "THIRD_PARTY_NOTICES.txt"));
  assert.match(readFileSync(path.join(root, "THIRD_PARTY_NOTICES.txt"), "utf8"), /hcl-edit \d/);
});
