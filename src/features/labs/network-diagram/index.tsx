"use client";

import type { ReactNode } from "react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ReactFlowProvider } from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { Plug } from "lucide-react";
import type { LabNetwork } from "@/lib/tauri";
import { cn } from "@/lib/class-names";
import { useLocale, useT } from "@/lib/i18n";
import { Flow, type Tab } from "@/features/labs/network-diagram/flow";
import { Attacker, MIN_ZOOM, Machine } from "@/features/labs/network-diagram/model";
import { CopyText } from "@/features/labs/network-diagram/copy-text";
import { HostHeader, hasPortTabs } from "@/features/labs/network-diagram/host-header";
import type { Place } from "@/features/labs/place";
import { FitWidthControls, fitShellSize, useFitWidth } from "@/features/labs/network-diagram/fit-width";
import { topology } from "@/features/labs/network-diagram/topology";
import { MachineStates } from "@/features/labs/network-diagram/machine-states";

// The lab network diagram. Facts come from Docker (networks, interfaces, ports) or the lab's
// declarations (services); ELK lays them out (topology.ts -> layout.ts), React Flow draws them
// (flow.tsx, nodes.tsx, edges.tsx). Each network is a zone with its bridge on the top edge, uplinked
// under the card header when it has a route out; machines on one network sit in its zone, a
// machine on several (a pivot) sits between them in attack order. The attack box is a host on
// the network it joined. Published ports are tabs on the card's bottom edge (the host's wall).

/** What the diagram lays out, as one string: it is laid out again only when this changes (not on
 *  every status poll, nor when a machine's state does: its card reads that live, `MachineStates`).
 *  The labels are drawn in the current language: a language change re-lays them out too. */
export function topologySig(locale: string, machines: Machine[], networks: LabNetwork[], attacker: Attacker) {
  return (
    `${locale}#` +
    machines.map(machineSig).join("|") +
    `#${networks.map((n) => `${n.name}=${n.subnet}${n.internal ? "!" : ""}`).join(",")}` +
    `#${attacker?.running ? `${attacker.ip}@${attacker.labNetwork ?? ""}` : "off"}`
  );
}

/** One machine's part of the signature: what its card and links draw, but its state (read live,
 *  `MachineStates`). */
function machineSig(m: Machine): string {
  const interfaces = m.interfaces.map((i) => `${i.network}=${i.ip}`).join(",");
  const services = m.services.map((v) => `${v.name}=${v.kind}/${v.ports.join("+")}`).join(",");
  const ports = m.ports.map((p) => `${String(p.published)}-${String(p.target)}`).join(",");
  return `${m.name}:${m.ip}:${m.infra ? "infra" : ""}:${interfaces}:${services}:${ports}`;
}

/** The shell's size for the graph (`graph`, the drawing's size plus its vertical margins; the
 *  side margins are 24px each) at the shell's width. A wide lab is never shrunk below a readable
 *  zoom: its canvas grows past the card instead, and the card scrolls sideways (trackpad,
 *  shift+wheel, scrollbar). Tall labs get room instead of being shrunk to fit. */
export function shellSize(graph: { w: number; h: number } | null, width: number) {
  const fit = graph && width ? Math.min(1.05, (width - 48) / Math.max(graph.w, 1)) : 1;
  const scale = Math.max(fit, MIN_ZOOM);
  const canvas = graph && width ? Math.max(width, Math.ceil(graph.w * scale + 48)) : width;
  const height = graph ? Math.round(Math.min(720, Math.max(220, graph.h * scale))) : 430;
  return { canvas, height };
}

/** The shell's width, tracked so a resized window re-fits. */
function useShellWidth() {
  const shell = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const el = shell.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => {
      setWidth(Math.round(e.contentRect.width));
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
    };
  }, []);
  return [shell, width] as const;
}

/** A published port's address on this machine. */
const localUrl = (port: number) => `http://127.0.0.1:${String(port)}`;

/** The published ports as tabs on the card's bottom edge, following the sideways scroll. */
function PortTabs({ tabs, scrollX }: { tabs: Tab[]; scrollX: number }) {
  const t = useT();
  return (
    <div className="port-tabs">
      {tabs.map((tab) => (
        <span key={tab.id} className="port-tab" style={{ left: tab.left - scrollX }} title={t("diagram.host.portTab", { url: localUrl(tab.port) })}>
          <CopyText text={localUrl(tab.port)}>
            <Plug size={11} />
            <span className="mono">
              <span className="port-tab-host">localhost</span>:{tab.port}
            </span>
          </CopyText>
        </span>
      ))}
    </div>
  );
}

/** Each machine's state by its name, the same map until one changes. */
function useMachineStates(machines: Machine[]) {
  const sig = JSON.stringify(machines.map((m) => [m.name, m.state]));
  return useMemo(() => new Map(JSON.parse(sig) as [string, string][]), [sig]);
}

type DiagramProps = {
  machines: Machine[];
  networks?: LabNetwork[];
  attacker?: Attacker;
  /** Where the lab runs: the host card's logo and name (null: this machine, unnamed). */
  place?: Place | null;
  /** Always fitted to the card's width, never scrolled (a setup self-test beside its log). */
  fitted?: boolean;
  /** With no machine to draw: the host card says this instead (a setup self-test's lab before it
   *  starts or once removed), led by `mark`. */
  note?: { text: string; mark: ReactNode } | null;
};

export function NetworkDiagram(props: DiagramProps) {
  if (props.note && props.machines.length === 0) return <EmptyHost place={props.place ?? null} note={props.note} />;
  return <DrawnDiagram {...props} />;
}

/** The host card with nothing drawn on it: why, in a line. */
function EmptyHost({ place, note }: { place: Place | null; note: { text: string; mark: ReactNode } }) {
  return (
    <div className="hostcard">
      <HostHeader place={place} />
      <div className="dotted-canvas flex min-h-56 flex-col items-center justify-center gap-2.5 rounded-b-panel px-6 text-center text-[0.8125rem] text-muted-foreground">
        {note.mark}
        <span>{note.text}</span>
      </div>
    </div>
  );
}

/** The drawing's topology (rebuilt only when what it draws changes) and its layout's signature
 *  (the key that lays it out again: a state change alone doesn't). */
function useTopology(machines: Machine[], networks: LabNetwork[], attacker: Attacker) {
  const locale = useLocale();
  const sig = topologySig(locale, machines, networks, attacker);
  // eslint-disable-next-line react-hooks/exhaustive-deps -- sig captures everything drawn
  const topo = useMemo(() => topology(machines, networks, attacker), [sig]);
  return { topo, sig };
}

/** The drawing's size once laid out (null before), and the callback the layout reports it to. */
function useGraphSize() {
  const [graph, setGraph] = useState<{ w: number; h: number } | null>(null);
  const onSize = useCallback((w: number, h: number) => {
    setGraph({ w, h });
  }, []);
  return [graph, onSize] as const;
}

function DrawnDiagram({ machines, networks = [], attacker = null, place = null, fitted = false }: DiagramProps) {
  const { topo, sig } = useTopology(machines, networks, attacker);
  const [shell, width] = useShellWidth();
  const [graph, onSize] = useGraphSize();
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [scrollX, setScrollX] = useState(0);
  // Wider than the card at a readable zoom: it scrolls, unless the player chose to fit it.
  const [chosen, setFit] = useFitWidth();
  const natural = shellSize(graph, width);
  const wide = natural.canvas - width > 1;
  const { canvas, height } = (fitted || chosen) && wide ? fitShellSize(graph, width) : natural;
  // A wider window can leave less (or nothing) to scroll: the browser clamps the scroller's
  // offset without always firing a scroll event, so read it back, or the fades and the port tabs
  // would keep the old offset.
  const scroller = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (scroller.current) setScrollX(scroller.current.scrollLeft);
  }, [canvas, width]);

  return (
    <div className={cn("hostcard", hasPortTabs(machines) && "hostcard-docked")}>
      <HostHeader
        place={place}
        tools={
          fitted ? null : (
            <FitWidthControls
              wide={wide}
              fit={chosen}
              onFit={setFit}
              moreRight={canvas - width - scrollX > 1}
              onScrollMore={() => scroller.current?.scrollBy({ left: Math.round(width * 0.8), behavior: "smooth" })}
            />
          )
        }
      />
      <div
        ref={shell}
        className="topology-shell"
        style={{ height }}
        // Fades on the sides that have more to scroll to, so a wide lab reads as scrollable.
        data-more-left={scrollX > 1 || undefined}
        data-more-right={canvas - width - scrollX > 1 || undefined}
        data-fit={((fitted || chosen) && wide) || undefined}
      >
        <div
          ref={scroller}
          className="topology-scroll"
          onScroll={(e) => {
            setScrollX(e.currentTarget.scrollLeft);
          }}
        >
          <div className="topology-canvas" style={{ width: canvas || "100%" }}>
            <MachineStates.Provider value={useMachineStates(machines)}>
              <ReactFlowProvider key={sig}>
                <Flow topo={topo} onSize={onSize} onTabs={setTabs} width={canvas} height={height} />
              </ReactFlowProvider>
            </MachineStates.Provider>
          </div>
        </div>
        <PortTabs tabs={tabs} scrollX={scrollX} />
      </div>
    </div>
  );
}
