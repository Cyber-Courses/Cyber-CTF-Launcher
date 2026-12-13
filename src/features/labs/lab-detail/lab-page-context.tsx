"use client";

import { createContext, useContext } from "react";
import type { LabDetailProps, LabPage } from "@/features/labs/lab-detail/use-lab-detail";

/** The open lab's page (its derived state and handlers) and the props it was opened with. */
export type LabPageValue = { page: LabPage; props: LabDetailProps };

const LabPageContext = createContext<LabPageValue | null>(null);

/** Gives a lab page's sections its page and props (`LabDetail`). */
export const LabPageProvider = LabPageContext.Provider;

/** The open lab's page and props, for a section of it: none is drawn outside one. */
export function useLabPage(): LabPageValue {
  const value = useContext(LabPageContext);
  if (!value) throw new Error("a lab page's section is drawn outside its page");
  return value;
}
