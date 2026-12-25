// SPDX-License-Identifier: Apache-2.0
// Installs the packed npm package (scripts/build-npm.sh first), bundles its ES module
// build with esbuild and runs the bundles: `npm ci && npm test` in this directory.
"use strict";

const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { after, before, test } = require("node:test");
const { pathToFileURL } = require("node:url");
const esbuild = require("esbuild");

const source = 'resource "aws_s3_bucket" "logs" {\n  bucket = "é"\n}\n';
let app;
let installed;

before(() => {
  app = fs.mkdtempSync(path.join(os.tmpdir(), "hcl-bundle-"));
  installed = path.join(app, "node_modules/@arkwarden/hcl-parser");
  fs.mkdirSync(installed, { recursive: true });
  const npmDir = path.join(__dirname, "../../npm");
  const tarball = execFileSync("npm", ["pack", "--pack-destination", app], { cwd: npmDir, encoding: "utf8" });
  execFileSync("tar", ["-xzf", path.join(app, tarball.trim()), "-C", installed, "--strip-components=1"]);
  fs.writeFileSync(path.join(app, "main.mjs"), 'export * from "@arkwarden/hcl-parser/web";\n');
});

after(() => fs.rmSync(app, { recursive: true, force: true }));

for (const platform of ["browser", "node"]) {
  test(`the ES module build bundles for ${platform} without Node.js built-ins and parses`, async () => {
    const outfile = path.join(app, `out-${platform}.mjs`);
    const { warnings } = await esbuild.build({
      absWorkingDir: app,
      entryPoints: ["main.mjs"],
      bundle: true,
      format: "esm",
      platform,
      outfile,
      logLevel: "silent",
    });
    assert.deepEqual(warnings, []);
    assert.doesNotMatch(fs.readFileSync(outfile, "utf8"), /__dirname|__require|\brequire\(|from "(node:|fs|path)/);
    const bundle = await import(pathToFileURL(outfile));
    assert.throws(() => bundle.parse(source), /call `await init\(\)` first/);
    const bytes = fs.readFileSync(path.join(installed, "dist/arkwarden_hcl_parser_bg.wasm"));
    await bundle.init(platform === "node" ? bytes : new Response(bytes, { headers: { "content-type": "application/wasm" } }));
    const nodeEntry = require(installed);
    assert.deepEqual(bundle.parse(source), nodeEntry.parse(source));
    assert.equal(bundle.MAX_SOURCE_BYTES, nodeEntry.MAX_SOURCE_BYTES);
    assert.throws(() => bundle.parse("a = \n"), (err) => err.line === 1 && err.reason.length > 0);
    assert.throws(() => bundle.parse(1), TypeError);
  });
}

test("init takes a URL, and without one fetches the module beside it", async (t) => {
  const bytes = fs.readFileSync(path.join(installed, "dist/arkwarden_hcl_parser_bg.wasm"));
  const fetched = [];
  t.mock.method(globalThis, "fetch", async (url) => {
    fetched.push(String(url));
    return new Response(bytes, { headers: { "content-type": "application/wasm" } });
  });
  const web = path.join(installed, "dist/web.mjs");
  const bundle = await import(pathToFileURL(web));
  await bundle.init();
  assert.deepEqual(fetched, [String(pathToFileURL(path.join(installed, "dist/arkwarden_hcl_parser_bg.wasm")))]);
  assert.equal(bundle.parse("a = 1\n").attributes[0].expression, "1");

  // A second copy of the module, loaded from a URL given to it.
  fs.cpSync(path.join(installed, "dist"), path.join(app, "copy"), { recursive: true });
  const other = await import(pathToFileURL(path.join(app, "copy/web.mjs")));
  await other.init(new URL("https://example.test/parser.wasm"));
  assert.equal(fetched[1], "https://example.test/parser.wasm");
  assert.equal(other.parse("a = 1\n").attributes.length, 1);
});
