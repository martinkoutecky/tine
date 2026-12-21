import { installPageActions } from "../ui";
import { openShareDialog } from "../shareState";
import { renameOrMergePage, renameOutcomeMessage, requestDailyJournalTemplate, switchGraph } from "../graph";

installPageActions({ share: page => openShareDialog({ page }), renameOrMergePage, renameOutcomeMessage, requestDailyJournalTemplate, switchGraph });
