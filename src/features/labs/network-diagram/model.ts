import { Box, Database, Globe2, Terminal, Workflow, Zap, type LucideIcon } from "lucide-react";
import type { LabInterface, LabMachine, LabPort } from "@/lib/tauri";
import { translate } from "@/lib/i18n";

// Shared types, colours and helpers for the lab network diagram.

type Port = LabPort;
export type Machine = LabMachine;
export type Attacker = { running: boolean; ip: string; labNetwork?: string } | null;

// Colours are CSS custom properties (globals.css), so the diagram follows Dark, Black and Light.
export const attack = "var(--you)"; // violet: you, the attacker, and your link into the lab network

export function isIp(s: string) {
  return /^\d{1,3}\.\d{1,3}\./.test(s);
}

/** Compose's implicit network is "default"; to a player it's just the lab network. */
export function netLabel(name: string) {
  return name === "default" ? translate("diagram.lab") : name;
}

/** A dashed network segment (area) that frames the nodes inside it. `label` is the network's
 *  name; `detail` (its subnet) goes on a second line. */
export type ZoneData = { label: string; detail?: string; tone?: "attack"; isolated?: boolean; labelLeft?: number; portW?: number; portE?: number };

type ServiceType = "database" | "web" | "cache" | "worker" | "ssh" | "service";
/** One row of a machine card: a service and the ports it listens on. */
export type ServiceRow = { title: string; type: ServiceType; label: string; ports: Port[] };
export type ComputerData = {
  hostname: string;
  /** What the machine is, as a word (its service type's label): the card's line under the name. */
  kind: string;
  type: ServiceType;
  ifaces: LabInterface[];
  running: boolean;
  state: string;
  ports: Port[];
  rows: ServiceRow[];
};

export const serviceMeta: Record<ServiceType, { icon: LucideIcon; color: string }> = {
  database: { icon: Database, color: "var(--hue-sky)" },
  web: { icon: Globe2, color: "var(--hue-violet)" },
  cache: { icon: Zap, color: "var(--hue-amber)" },
  worker: { icon: Workflow, color: "var(--hue-grey)" },
  ssh: { icon: Terminal, color: "var(--hue-mint)" },
  service: { icon: Box, color: "var(--hue-grey)" },
};

/** A service type as a word, in the current language. */
export const serviceLabel = (type: ServiceType) => translate(`diagram.services.${type}`);

/** A declared kind, mapped onto the known looks; anything else is a plain service. */
function declaredType(kind: string): ServiceType {
  const k = kind.toLowerCase();
  return k === "database" || k === "web" || k === "cache" || k === "worker" || k === "ssh" ? k : "service";
}

/** The handle id of a published port, on the right edge of its service's box. */
export const publishHandle = (published: number) => `pub-${String(published)}`;

/** The card's service rows. Declared services (compose labels) each get a row with their
 *  ports. Container ports none of them claims are left out: they are the image's own EXPOSE
 *  defaults (a MySQL image exposes 3306/33060 even when the lab's database listens on 3207),
 *  not lab services, and listing them as "other ports" only sends the player to doors that
 *  aren't open. With nothing declared, one row: what the machine is, its look, every port; none
 *  when it would name nothing (a plain "service" with no port, as a setup self-test's containers). */
export function serviceRows(m: Machine, ports: Port[], fallback: ServiceType): ServiceRow[] {
  const declared = m.services;
  if (declared.length === 0 && ports.length === 0 && fallback === "service") return [];
  if (declared.length === 0) return [{ title: serviceLabel(fallback), type: fallback, label: serviceLabel(fallback), ports }];
  const byTarget = (n: number) => ports.find((p) => (p.target || p.published) === n) ?? { published: 0, target: n };
  return declared.map((d) => ({ title: d.name, type: declaredType(d.kind), label: d.kind || serviceLabel("service"), ports: d.ports.map(byTarget) }));
}

/** What a machine is, by its name (`db`, `api`, `redis`…). */
export function serviceType(name: string): ServiceType {
  const s = name.toLowerCase();
  if (/(maria|mysql|postgres|psql|mongo|sqlite|mssql|cassandra|database|[-_]db\b|^db)/.test(s)) return "database";
  if (/(redis|memcache|cache|valkey)/.test(s)) return "cache";
  if (/(nginx|caddy|apache|httpd|web|api|frontend|portal|gateway|proxy|node|php|python|flask|django|rails)/.test(s)) return "web";
  if (/(worker|queue|rabbit|kafka|job|cron|evidence|seed|init|place|curl)/.test(s)) return "worker";
  return "service";
}

export type Pt = { x: number; y: number };

export type LinkData = {
  label?: string;
  route?: Pt[];
  /** The link leaves from the middle of its handle's dot, this far in from the dot's outer edge
   *  (a published port's, drawn over its card: the dot is in plain sight). */
  inset?: number;
};

export const GREY = "var(--edge-line)";
export const GREEN = "var(--success)";
export const PIVOT = "var(--jewel)"; // a pivot's link on into a deeper network

export const BRIDGE = { w: 136, h: 60 };
/** The diagram is never drawn smaller than this (a wide lab scrolls instead). */
export const MIN_ZOOM = 0.6;
export const ANCHOR = 2; // a published port's anchor node, a point on the card's edge

/** The drawing's extent; `docked` = it has published ports, whose tabs sit on the card's edge. */
export type Bounds = { x: number; y: number; w: number; h: number; docked: boolean };
