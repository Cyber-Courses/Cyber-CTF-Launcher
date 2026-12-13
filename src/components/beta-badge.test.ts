import { describe, expect, it } from "vitest";
import { isBetaProvider } from "@/components/beta-badge";
import { CLOUD_PROVIDERS } from "@/lib/tauri";

describe("beta places", () => {
  it("are ESXi, Parallels and every cloud account, not Proxmox or the other hypervisors", () => {
    expect(isBetaProvider("vmware_esxi")).toBe(true);
    for (const cloud of CLOUD_PROVIDERS) expect(isBetaProvider(cloud)).toBe(true);
    expect(isBetaProvider("parallels")).toBe(true);
    expect(isBetaProvider("proxmox")).toBe(false);
    expect(isBetaProvider("virtualbox")).toBe(false);
    expect(isBetaProvider(null)).toBe(false);
  });
});
