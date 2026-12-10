// node --test scripts/setup.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { setupName, subsystem } from "./setup.mjs";

test("the setup is named after the version", () => {
  assert.equal(setupName("0.2.0"), "TronicCAD-Setup-0.2.0.exe");
  assert.equal(setupName("1.0.0-beta.3"), "TronicCAD-Setup-1.0.0-beta.3.exe");
  for (const bad of ["", "1.0", "1.0.0/../x", "v1.0.0"]) assert.throws(() => setupName(bad));
});

function program(kind) {
  const bytes = Buffer.alloc(0x200);
  bytes.writeUInt16LE(0x5a4d, 0);
  bytes.writeUInt32LE(0x80, 0x3c);
  bytes.writeUInt32LE(0x4550, 0x80);
  bytes.writeUInt16LE(kind, 0x80 + 0x5c);
  return bytes;
}

test("window and console programs are told apart", () => {
  assert.equal(subsystem(program(2)), 2);
  assert.equal(subsystem(program(3)), 3);
  assert.throws(() => subsystem(Buffer.from("not a program")));
});
