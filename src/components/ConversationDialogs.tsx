import type { ClaudeRelocateCandidate } from "../lib/claudeRelocate";
import type {
  ClaudeRelocateResultDto,
  ConversationSessionRow,
  Filter,
  MoveSessionsToTrashResult,
  SessionTrashTargetRef,
  WorkNotesSessionSummary,
} from "../types";
import { ClaudeRelocateDialog } from "./ClaudeRelocateDialog";
import { ConversationPushDialog } from "./ConversationPushDialog";
import { ConversationSummaryDialog } from "./ConversationSummaryDialog";
import { ConversationSummaryViewDialog } from "./ConversationSummaryViewDialog";
import { SessionTrashPreviewDialog } from "./SessionTrashPreviewDialog";

export function ConversationDialogs({
  filter,
  pushOpen,
  onClosePush,
  onOpenRemoteServerSettings,
  summaryTarget,
  onCloseSummary,
  onGeneratedSummary,
  viewTarget,
  onCloseViewSummary,
  trash,
  relocate,
}: {
  filter: Filter;
  pushOpen: boolean;
  onClosePush: () => void;
  onOpenRemoteServerSettings?: () => void;
  summaryTarget: ConversationSessionRow | null;
  onCloseSummary: () => void;
  onGeneratedSummary: (session: ConversationSessionRow, summaries: WorkNotesSessionSummary[]) => void;
  viewTarget: ConversationSessionRow | null;
  onCloseViewSummary: () => void;
  trash: {
    previewOpen: boolean;
    selectedTargets: SessionTrashTargetRef[];
    closePreview: () => void;
    handleMoveCompleted: (result: MoveSessionsToTrashResult) => void;
  };
  relocate: {
    candidates: ClaudeRelocateCandidate[] | null;
    close: () => void;
    handleRelocated: (result: ClaudeRelocateResultDto) => void;
  };
}) {
  return (
    <>
      {pushOpen ? (
        <ConversationPushDialog
          filter={filter}
          onClose={onClosePush}
          onOpenSettings={() => onOpenRemoteServerSettings?.()}
        />
      ) : null}
      {summaryTarget ? (
        <ConversationSummaryDialog
          session={summaryTarget}
          onClose={onCloseSummary}
          onGenerated={(summaries) => onGeneratedSummary(summaryTarget, summaries)}
        />
      ) : null}
      {viewTarget ? (
        <ConversationSummaryViewDialog session={viewTarget} onClose={onCloseViewSummary} />
      ) : null}
      {trash.previewOpen ? (
        <SessionTrashPreviewDialog
          targets={trash.selectedTargets}
          onClose={trash.closePreview}
          onMoved={trash.handleMoveCompleted}
        />
      ) : null}
      {relocate.candidates ? (
        <ClaudeRelocateDialog
          candidates={relocate.candidates}
          onClose={relocate.close}
          onRelocated={relocate.handleRelocated}
        />
      ) : null}
    </>
  );
}
