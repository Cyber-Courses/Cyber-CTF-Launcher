"use client";

import { Button } from "@/components/ui/button";
import { ChoiceAction } from "@/components/ui/choice-card";
import { SelfTest, type SelfTestResult, type SelfTestTarget } from "@/features/machine/self-test";
import { useT } from "@/lib/i18n";

/** "Add a provider"'s last step: the provider's own test, as the first setup's test step runs it
 *  (on its own, as the step opens), and once it passes, "Use by default" unless it is the
 *  default already. */
export function ProviderTest({
  kind,
  target,
  result,
  onResult,
  isDefault,
  busy = false,
  onUseDefault,
}: {
  kind: "docker" | "vm";
  target: SelfTestTarget;
  /** This window's run: coming back to a passed step shows it, it doesn't run another. */
  result: SelfTestResult;
  onResult: (r: SelfTestResult) => void;
  isDefault: boolean;
  busy?: boolean;
  onUseDefault: () => void;
}) {
  const t = useT();
  return (
    <div className="space-y-4">
      <SelfTest
        kind={kind}
        title={t(kind === "docker" ? "machine.selfTest.containerTitle" : "machine.selfTest.vmTitle")}
        description={t(kind === "docker" ? "machine.body.dockerTestDescription" : "machine.body.vmTestDescription")}
        target={target}
        auto={result === "idle"}
        onResult={onResult}
        flat
      />
      {result === "ok" && !isDefault && (
        <ChoiceAction>
          <span className="text-[0.8125rem] text-muted-foreground">{t("machine.add.passed")}</span>
          <Button variant="primary" size="sm" disabled={busy} onClick={onUseDefault}>
            {t("machine.screen.useDefault")}
          </Button>
        </ChoiceAction>
      )}
    </div>
  );
}
