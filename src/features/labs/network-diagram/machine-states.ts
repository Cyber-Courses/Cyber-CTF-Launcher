"use client";

import { createContext } from "react";

/** Each machine's state now, by its name: read by its card, so a machine coming up changes its
 *  card's word and dot without the diagram being laid out again. */
export const MachineStates = createContext<ReadonlyMap<string, string>>(new Map());
