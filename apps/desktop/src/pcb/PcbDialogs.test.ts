import { describe, expect, it } from "vitest";
import { packagesHere } from "./PcbDialogs";

describe("manufacturing export formats", () => {
  it("offer ZIP everywhere first and tar.gz only on macOS and Linux", () => {
    expect(packagesHere("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")).toEqual(["zip", "files"]);
    expect(packagesHere("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)")).toEqual(["zip", "tar-gz", "files"]);
    expect(packagesHere("Mozilla/5.0 (X11; Linux x86_64)")).toEqual(["zip", "tar-gz", "files"]);
  });
});
