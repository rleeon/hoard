import { describe, expect, it } from "vitest";
import { isLocalHost, normalizeServerUrl } from "./serverUrl";

describe("normalizeServerUrl", () => {
  it("speaks plain http to a box on the local network", () => {
    expect(normalizeServerUrl("ubserver:12421")).toBe("http://ubserver:12421");
    expect(normalizeServerUrl(" 192.168.1.20:12421 ")).toBe("http://192.168.1.20:12421");
    expect(normalizeServerUrl("100.65.71.34:12421")).toBe("http://100.65.71.34:12421");
  });

  it("assumes TLS for a public domain", () => {
    expect(normalizeServerUrl("saves.example.com")).toBe("https://saves.example.com");
  });

  it("keeps a scheme that was typed", () => {
    expect(normalizeServerUrl("http://saves.example.com")).toBe("http://saves.example.com");
  });

  it("refuses a name that cannot be a host", () => {
    expect(normalizeServerUrl("mi servidor")).toBeNull();
    expect(normalizeServerUrl("   ")).toBeNull();
  });
});

describe("isLocalHost", () => {
  it("tells private ranges from public ones", () => {
    expect(isLocalHost("172.16.0.1")).toBe(true);
    expect(isLocalHost("172.32.0.1")).toBe(false);
    expect(isLocalHost("8.8.8.8")).toBe(false);
    expect(isLocalHost("nas.local")).toBe(true);
  });
});
