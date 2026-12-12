"use client";

import { agentInfo, type AgentInfo } from "@/lib/tauri";
import { usePoll } from "@/lib/use-poll";
import { useKept, type Kept } from "@/lib/use-read";

/** How often this machine's agent is read again while signed in: it registers, goes online, and
 *  registers again for another account, in the background. */
const AGENT_POLL_MS = 5_000;

/** This machine's agent as the last read found it, or why that read failed (`undefined`: no
 *  failure). Both unset until the first read answers, and while signed out. */
export type AgentRead = Kept<AgentInfo>;

/** This machine's agent while `loggedIn`, read again as it registers. A failed read keeps the last
 *  answer and is logged once, not on every poll that repeats it. */
export function useAgentInfo(loggedIn: boolean): AgentRead {
  const { kept, answered, failed } = useKept<AgentInfo>("reading this machine's agent");
  usePoll(agentInfo, AGENT_POLL_MS, { enabled: loggedIn, onValue: answered, onError: failed });
  return loggedIn ? kept : { value: null };
}
