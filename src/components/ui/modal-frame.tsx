"use client";

import { useRef } from "react";
import { cn } from "@/lib/class-names";
import { useFocusTrap } from "@/lib/use-focus-trap";

/** How a dialog is named: by its title's id (and its body's), or by a label of its own. */
type Named = { "aria-labelledby": string; "aria-describedby"?: string; "aria-label"?: never } | { "aria-label": string; "aria-labelledby"?: never };

/**
 * A modal dialog's frame: the scrim, and the glass card that takes the focus and keeps Tab in.
 * Escape calls `onCancel`, and so does a click on the scrim unless `scrimCancels` is false (a
 * question that must be answered on purpose). `className` sets the card's width (and any
 * scrolling); `padded` false leaves the card's insides to the caller. A dialog the app raises
 * over whatever is open (a quit, a website launch) is on the `top` layer.
 */
export function ModalFrame({
  role = "dialog",
  className,
  onCancel,
  scrimCancels = true,
  padded = true,
  top = false,
  children,
  ...aria
}: {
  role?: "dialog" | "alertdialog";
  className: string;
  onCancel: () => void;
  scrimCancels?: boolean;
  padded?: boolean;
  top?: boolean;
  children: React.ReactNode;
} & Named) {
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, true, onCancel);
  return (
    <div
      className={cn("animate-fade-in fixed inset-0 flex items-center justify-center bg-[var(--scrim)] p-4 backdrop-blur-[2px]", top ? "z-[60]" : "z-50")}
      onMouseDown={(e) => {
        if (scrimCancels && e.target === e.currentTarget) onCancel();
      }}
    >
      <div
        ref={ref}
        tabIndex={-1}
        role={role}
        aria-modal="true"
        className={cn("surface-glass w-full rounded-[1rem] outline-none", padded && "p-5", className)}
        {...aria}
      >
        {children}
      </div>
    </div>
  );
}
