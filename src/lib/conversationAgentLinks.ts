import type { ConversationAgentLink } from "../types";

/** 分支（同一段历史分叉出的另一场会话）。老后端不带 `kind`，一律按 subagent 读。 */
export function isBranchLink(link: ConversationAgentLink): boolean {
  return link.kind === "branch";
}

/** 时间线里按派出位置挂的只有 subagent；分支没有派出事件，另列。 */
export function subagentLinks(links: readonly ConversationAgentLink[]): ConversationAgentLink[] {
  return links.filter((link) => !isBranchLink(link));
}

export function branchLinks(links: readonly ConversationAgentLink[]): ConversationAgentLink[] {
  return links.filter(isBranchLink);
}
