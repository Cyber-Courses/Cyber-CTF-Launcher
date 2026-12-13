"use client";

/** The Cloud page: connect a cloud account (AWS, Azure or GCP) and run labs as throwaway
 *  instances in it. Kept separate from the Server page so each evolves on its own. */

import { Plus } from "lucide-react";
import { Panel } from "@/components/ui/panel";
import { Button } from "@/components/ui/button";
import { NoticePanel } from "@/components/ui/notice-panel";
import { PageHeader } from "@/components/ui/page-header";
import { Spinner } from "@/components/ui/spinner";
import { CloudEmptyState } from "@/features/cloud/cloud-empty-state";
import { AccountsPanel, BudgetPanel, ConnectProviders, RunningCloudLabs } from "@/features/cloud/cloud-panels";
import { unconnectedProviders } from "@/features/cloud/cloud-model";
import { useCloudPage, type CloudPage } from "@/features/cloud/use-cloud-page";
import type { CloudProvider, ServerHost } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

/** The Cloud page; `loggedIn` keys its catalogue as Labs and Home key theirs (see `useLabs`). */
export function CloudScreen({ loggedIn }: { loggedIn: boolean }) {
  const t = useT();
  const page = useCloudPage(loggedIn);
  const { hosts, error, labsError, running } = page;
  const setUp = () => {
    page.openSetup();
  };
  return (
    <div className="space-y-5">
      <PageHeader
        title={t("cloud.screen.title")}
        lead={t("cloud.screen.lead")}
        // One way in at a time: while a main provider isn't connected, the Connect row under the
        // accounts offers them and any other; once each is, the header's Set up takes over.
        actions={
          hosts && hosts.length > 0 && unconnectedProviders(hosts).length === 0 ? (
            <Button variant="outline" size="sm" onClick={setUp}>
              <Plus className="size-3.5" /> {t("cloud.screen.setUp")}
            </Button>
          ) : undefined
        }
      />
      {error && <NoticePanel tone="fail">{error}</NoticePanel>}
      {labsError && <NoticePanel tone="fail">{t("cloud.screen.catalogueUnread", { why: labsError })}</NoticePanel>}
      <OverBudgetNotice over={page.over} />
      {running.length > 0 && <RunningCloudLabs labs={running} statuses={page.statuses} isBusy={page.isBusy} onStop={page.stopLab} />}
      <Accounts page={page} onSetup={setUp} />
      {page.budgeted.map(({ host, limit }) => (
        <BudgetPanel key={host.id} host={host} limit={limit} spend={page.spend[host.id]} />
      ))}
    </div>
  );
}

function OverBudgetNotice({ over }: { over: ServerHost[] }) {
  const t = useT();
  if (over.length === 0) return null;
  return (
    <NoticePanel tone="fail">
      {over.length === 1 ? t("cloud.screen.overOne", { name: over[0].name }) : t("cloud.screen.overMany", { count: over.length })}
    </NoticePanel>
  );
}

/** The accounts: loading, the empty state while there is none (the main providers' logos), else
 *  the connected accounts, then apart from them the main providers not connected yet. */
function Accounts({ page, onSetup }: { page: CloudPage; onSetup: () => void }) {
  const t = useT();
  const connect = (provider: CloudProvider) => {
    page.openSetup(null, provider);
  };
  if (page.hosts === null)
    return (
      <Panel>
        <div className="flex items-center gap-2 px-4 py-4 text-[0.8125rem] text-muted-foreground">
          <Spinner className="size-4" /> {t("cloud.screen.loading")}
        </div>
      </Panel>
    );
  if (page.hosts.length === 0) return <CloudEmptyState onSetup={onSetup} />;
  return (
    <>
      <AccountsPanel
        accounts={page.hosts}
        tests={page.tests}
        budgets={page.budgets}
        spend={page.spend}
        onTest={page.test}
        onEdit={page.openSetup}
        onRemove={page.remove}
      />
      <ConnectProviders providers={unconnectedProviders(page.hosts)} onConnect={connect} onOther={onSetup} />
    </>
  );
}
