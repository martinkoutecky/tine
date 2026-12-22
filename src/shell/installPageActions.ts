import { installPageActions } from "../ui";
import { openShareDialog } from "../shareState";
import { renameOrMergePage, renameOutcomeMessage, pendingJournalTemplate, requestDailyJournalTemplate, switchGraph } from "../graph";

installPageActions({ share: page => openShareDialog({ page }), renameOrMergePage, renameOutcomeMessage, pendingJournalTemplate, requestDailyJournalTemplate, switchGraph });
