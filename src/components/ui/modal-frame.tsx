"use client";

import { useRef } from "react";
import { cn } from "@/lib/class-names";
import { useFocusTrap } from "@/lib/use-focus-trap";

/**
 * A modal dialog's frame: the scrim, and the glass card that takes the focus and keeps Tab in.
 * Escape and a click on the scrim call `onCancel`. `className` sets the card's width (and any
 * scrolling); the caller names it with `aria-labelledby` (and `aria-describedby`).
 */
export function ModalFrame({
  role = "dialog",
  className,
  onCancel,
  children,
  ...aria
}: {
  role?: "dialog" | "alertdialog";
  className: string;
  onCancel: () => void;
  children: React.ReactNode;
  "aria-labelledby": string;
  "aria-describedby"?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, true, onCancel);
  return (
    <div
      className="animate-fade-in fixed inset-0 z-50 flex items-center justify-center bg-[var(--scrim)] p-4 backdrop-blur-[2px]"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div ref={ref} tabIndex={-1} role={role} aria-modal="true" className={cn("surface-glass w-full rounded-[1rem] p-5 outline-none", className)} {...aria}>
        {children}
      </div>
    </div>
  );
}
