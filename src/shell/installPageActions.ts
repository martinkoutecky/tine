import { installPageActions } from "../ui";
import { openShareDialog } from "../shareState";
import { renameOrMergePage, renameOutcomeMessage, dailyTemplate, pendingJournalTemplate, requestDailyJournalTemplate, switchGraph } from "../graph";

installPageActions({ share: page => openShareDialog({ page }), renameOrMergePage, renameOutcomeMessage, dailyTemplate, pendingJournalTemplate, requestDailyJournalTemplate, switchGraph });
