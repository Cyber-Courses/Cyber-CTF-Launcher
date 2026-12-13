"use client";

import { Badge } from "@/components/ui/badge";
import { useT } from "@/lib/i18n";
import { isCloudProvider, type Provider } from "@/lib/tauri";

/** Where labs run that the owner hasn't tested at length yet: every cloud account and ESXi. Shown
 *  as Beta wherever the player picks or sees one. */
export const isBetaProvider = (provider: Provider | null | undefined): boolean =>
  provider === "vmware_esxi" || provider === "parallels" || isCloudProvider(provider);

/** The Beta badge beside a name, its hint on hover. */
export function BetaBadge() {
  const t = useT();
  return (
    <Badge variant="warning" title={t("servers.beta.hint")}>
      {t("servers.beta.label")}
    </Badge>
  );
}

/** `name`, with the Beta badge after it when `provider` is in beta. */
export function NameWithBeta({ name, provider }: { name: string; provider: Provider | null | undefined }) {
  return (
    <>
      {name}
      {isBetaProvider(provider) && <BetaBadge />}
    </>
  );
}
