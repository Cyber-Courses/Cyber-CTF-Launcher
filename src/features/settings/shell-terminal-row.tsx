"use client";

import { useState } from "react";
import { Badge } from "@/components/ui/badge";
import { RadioList, RadioRow } from "@/components/ui/radio-row";
import { Row } from "@/features/settings/settings-layout";
import { getAttackShellSystem, setAttackShellSystem } from "@/lib/settings";
import { useT } from "@/lib/i18n";

/** Where the attack box's shell opens: the app's own shell window (the default), or the system's
 *  terminal app. */
export function ShellTerminalRow({ onSaved }: { onSaved: () => void }) {
  const t = useT();
  const [system, setSystem] = useState(() => getAttackShellSystem());
  const choose = (on: boolean) => {
    setAttackShellSystem(on);
    setSystem(on);
    onSaved();
  };
  return (
    <Row stacked title={t("settings.attackBox.shell.title")} description={t("settings.attackBox.shell.description")}>
      <RadioList label={t("settings.attackBox.shell.title")} className="mt-3">
        <RadioRow
          compact
          selected={!system}
          onSelect={() => {
            choose(false);
          }}
          title={
            <>
              {t("settings.attackBox.shell.app")} <Badge>{t("settings.attackBox.default")}</Badge>
            </>
          }
          subtitle={t("settings.attackBox.shell.appNote")}
        />
        <RadioRow
          compact
          selected={system}
          onSelect={() => {
            choose(true);
          }}
          title={t("settings.attackBox.shell.system")}
          subtitle={t("settings.attackBox.shell.systemNote")}
        />
      </RadioList>
    </Row>
  );
}
