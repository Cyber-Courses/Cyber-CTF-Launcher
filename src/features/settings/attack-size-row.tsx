"use client";

import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { BOX_SIZE_BOUNDS, getAttackSize, setAttackSize } from "@/lib/settings";
import { Row } from "@/features/settings/settings-layout";
import { useT } from "@/lib/i18n";

type SizeDraft = { cpus: string; memoryGb: string; diskGb: string };
type SizePart = keyof SizeDraft;
type Bounds = readonly [number, number];

const PARTS: SizePart[] = ["cpus", "memoryGb", "diskGb"];

/** `n` as a field shows it: blank for none. */
const shown = (n: number | null) => (n === null ? "" : String(n));

/** A field's text as a part of the size: none when blank, NaN when it isn't a whole number within
 *  `[lo, hi]`. */
function part(text: string, [lo, hi]: Bounds): number | null {
  const t = text.trim();
  if (t === "") return null;
  const n = Number(t);
  return Number.isInteger(n) && n >= lo && n <= hi ? n : Number.NaN;
}

/** The saved size as the fields show it (memory in GB). */
function savedDraft(): SizeDraft {
  const s = getAttackSize();
  return { cpus: shown(s.cpus), memoryGb: shown(s.memoryMb === null ? null : Math.round(s.memoryMb / 1024)), diskGb: shown(s.diskGb) };
}

/** The attack box's CPUs, memory and (a VM box's) disk: each blank keeps the box's own (a VM's
 *  40 GB disk, a desktop's 4 GB and 2 CPUs, else its engine's or hypervisor's default). Saved for
 *  boxes added from now on. */
export function AttackSizeRow({ onSaved }: { onSaved: () => void }) {
  const t = useT();
  const [saved, setSaved] = useState(savedDraft);
  const [draft, setDraft] = useState(saved);
  const parsed = {
    cpus: part(draft.cpus, BOX_SIZE_BOUNDS.cpus),
    memoryGb: part(draft.memoryGb, BOX_SIZE_BOUNDS.memoryGb),
    diskGb: part(draft.diskGb, BOX_SIZE_BOUNDS.diskGb),
  };
  const invalid = PARTS.some((k) => Number.isNaN(parsed[k]));
  const dirty = PARTS.some((k) => draft[k].trim() !== saved[k]);
  const save = () => {
    if (invalid || !dirty) return;
    setAttackSize({ cpus: parsed.cpus, memoryMb: parsed.memoryGb === null ? null : parsed.memoryGb * 1024, diskGb: parsed.diskGb });
    const now = { cpus: shown(parsed.cpus), memoryGb: shown(parsed.memoryGb), diskGb: shown(parsed.diskGb) };
    setSaved(now);
    setDraft(now);
    onSaved();
  };
  const field = (k: SizePart, label: string, unit?: string) => (
    <SizeField
      label={label}
      unit={unit}
      bounds={k === "cpus" ? BOX_SIZE_BOUNDS.cpus : k === "memoryGb" ? BOX_SIZE_BOUNDS.memoryGb : BOX_SIZE_BOUNDS.diskGb}
      value={draft[k]}
      invalid={Number.isNaN(parsed[k])}
      onChange={(v) => {
        setDraft({ ...draft, [k]: v });
      }}
    />
  );
  return (
    <Row stacked title={t("settings.attackBox.size.title")} description={t("settings.attackBox.size.description")}>
      <form
        className="mt-3 flex flex-wrap items-end gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        {field("cpus", t("settings.attackBox.size.cpus"))}
        {field("memoryGb", t("settings.attackBox.size.memory"), "GB")}
        {field("diskGb", t("settings.attackBox.size.disk"), "GB")}
        <Button type="submit" size="sm" variant="outline" disabled={!dirty || invalid}>
          {t("settings.attackBox.size.save")}
        </Button>
      </form>
      {invalid && <SizeBoundsNote />}
    </Row>
  );
}

/** One part's field: its label (and unit), blank for the box's own. */
function SizeField(props: { label: string; unit?: string; bounds: Bounds; value: string; invalid: boolean; onChange: (v: string) => void }) {
  const t = useT();
  return (
    <label className="flex min-w-0 flex-col gap-1 text-[0.75rem] text-muted-foreground">
      <span>
        {props.label}
        {props.unit && <span className="text-faint"> ({props.unit})</span>}
      </span>
      <Input
        fieldSize="sm"
        inputMode="numeric"
        aria-label={props.label}
        aria-invalid={props.invalid || undefined}
        placeholder={t("settings.attackBox.size.auto")}
        value={props.value}
        onChange={(e) => {
          props.onChange(e.target.value);
        }}
        title={t("settings.attackBox.size.range", { lo: props.bounds[0], hi: props.bounds[1] })}
        className="w-24"
      />
    </label>
  );
}

/** What each part may be, said under the fields when one isn't. */
function SizeBoundsNote() {
  const t = useT();
  return (
    <p className="mt-1.5 text-[0.75rem] text-destructive">
      {t("settings.attackBox.size.invalid", {
        cpus: BOX_SIZE_BOUNDS.cpus.join("–"),
        memory: BOX_SIZE_BOUNDS.memoryGb.join("–"),
        disk: BOX_SIZE_BOUNDS.diskGb.join("–"),
      })}
    </p>
  );
}
