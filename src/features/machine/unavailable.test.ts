import { describe, expect, it } from "vitest";
import { unavailableText } from "@/features/machine/unavailable";

describe("unavailableText", () => {
  it("names the program that wasn't found, and says just not installed when the core names none", () => {
    expect(unavailableText({ code: "notInstalled", args: { program: "virsh" } })).toBe("`virsh` was not found.");
    expect(unavailableText({ code: "notInstalled", args: { program: null } })).toBe("Not installed.");
  });

  it("fills a reason's sentence with its values, and says one without any as it is", () => {
    expect(unavailableText({ code: "pluginMissing", args: { plugin: "vagrant-libvirt" } })).toContain("vagrant-libvirt");
    expect(unavailableText({ code: "noKvm" })).toContain("/dev/kvm");
  });
});
