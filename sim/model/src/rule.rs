//! Every rule that can be left out, to see what breaks. Without anything left out the model is what it takes the page
//! to mean. The second half are the places where the page is silent or can be read in two ways: leaving one of them out
//! gives the other reading.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rule {
    // What the page says.
    /// D1
    StopForANewerLog,
    /// D2
    FlushTheLog,
    /// D3
    NumberWhenWhole,
    FlushTheText,
    FlushBeforeTheSwap,
    FlushAfterTheSwap,
    Look,
    LookTwice,
    /// D3: "it stays under its number, over a restart too"
    AlsoAfterARestart,
    /// D4
    OneEntry,
    EarlierFirst,
    /// D5
    NumberTells,
    /// D6 and T6: else it is compared with the last version.
    WhichVersion,
    /// D6: words of the last ten minutes stay
    YoungWordsStay,
    /// D7
    TwiceMeansIt,
    /// D8
    KeptTexts,
    /// D9
    LessIsBelievedSlowly,
    /// D10
    VoidFirst,
    /// 14, "Flush"
    NeverFlushAgain,

    /// D10: *loose* comes after the file has the text.
    LooseAfterwards,
    /// D8, "first".
    KeepFirst,

    // What the model had to add, or to choose.
    /// H1. A new log file begins with one entry that holds all that is owed, before any of it is carried out; what
    /// older files say is owed counts no more.
    NewLogCountsAlone,
    /// H2. It is begun between two errands, never while one is carried out.
    BeginBetweenErrands,
    /// H3. An act is refused only when its errands are void on the disk.
    StrikeBeforeRefusing,
    /// H4. What was swapped out is removed only when what it brought is in the log.
    RemoveOnlyWhatIsLogged,
    /// M4 (G4): an act is refused by leaving it out of a new log file, and only if there can be none by *void*.
    RefuseByANewFile,
    /// D2 (G3): the first entry of a log file also says which errands were tried.
    TriedGoesAlong,
    /// H22. If no log file can be made at a start: the last one is used on (H20). Else (M4, G5) nothing is carried
    /// out until there is room.
    GoOnWithoutRoom,
    /// H20. At a start the last log file is flushed before a new one is begun after it.
    FlushWhatWasRead,
    /// H23. A number that was tried and whose file was thrown away is not used again.
    TriedOnce,
    /// H24. "Never given twice" (M4): the numbers of files that still lie there count too, as their log may be gone.
    NumbersOfFilesCount,
    /// H25. An empty file is one being written: nobody has read that version.
    EmptyIsNoVersion,
    /// H26. What came out is a first coming also when it was not believed at once (D9): T6 says what its writer read.
    FirstTimeIsNoSecond,
    /// H27. If another program's version makes a deletion void, what was typed before it goes to the kept texts;
    /// and so does what was to be deleted, if the other had overwritten it before.
    DroppedDeletionKeeps,
    /// H28. What is found in a page's file before its deletion was carried out does not make that deletion void.
    DeletionFirst,
    /// D9 as of 55173bc: what is read first after a start is believed at once.
    FirstReadingIsBelieved,
    /// H31. An act is struck out by one line, else half of it may be left.
    VoidIsOneLine,
    /// H32. A new writer waits a moment before its first write, until the old one's last call is over.
    WaitForTheOldWriter,
    /// H34, H41 (M5). What another program wrote is flushed before an entry that ends what is owed for the page, and before
    /// an act over several files if it is the last version of one of them: its writer may not have done it.
    FlushWhatIsTakenIn,
    /// H33. What another program took away and brings back comes back: only what was removed here stays removed.
    BroughtBackComesBack,
    /// H30. At a next look, what the writer had read before its first piece is not new either.
    PiecesAreNoVersion,
    /// D8: a line of his that was removed here since the version he had read goes to the kept texts.
    HisOldLinesAreKept,
    /// D5 (H35): the page holds B, so it is swapped, also if the number holds B.
    PageTells,
    /// D3 (S37). The page holds what an owed errand leads to: somebody else has done it, also if later ones wait behind
    /// it, and a look says so as well. Without this rule it is as the store was before f1fbc2d: the look says so of every
    /// errand, whoever carries them out only of the last.
    LookAndErrandAgree,
    /// M8 (H42). A rename puts nothing under the number. So if *tried* stands in the log and another text lies there, the
    /// power took our rename back, and somebody had written into our file: the errand is not done, and his text is taken in.
    TriedPutsNothingThere,
    /// M8. What lies under the number of an owed errand is written over by the next try, never taken away before.
    NobodyTakesAway,
    /// M6: names in the graph's own folders carry the mark of the drawer.
    MarkOfTheDrawer,
    /// Of a rename or swap only one half may be left (exFAT; S16): what is in neither place is written once more from the
    /// log, and what is in both is not begun.
    RenamesTear,
    /// H39. What came out may be exactly what Tine wrote itself (the other half of a torn rename): nothing in it is new.
    OwnHalfIsNoVersion,
    /// S29. After a torn move the page's file may stand in the trash too, as one file with two names. Then that name goes
    /// first, as a rename between the two does nothing.
    OtherNameFirst,
    /// M5 (S15): first the folder is flushed where the text stands now, then the one it has left.
    FlushWhereItStandsFirst,
    /// D10 (S20): an act is struck out whole or not at all.
    ActsAreNotStruckHalf,
    /// H7. The name of a new log file is flushed too.
    FlushTheLogsName,
    /// H8. "Flush the folder" after the swap means both.
    FlushBothFolders,
    /// H9. Without a swap: first *tried*, then the look.
    TriedBeforeTheLook,
    /// H10. Before a deletion is given up: does it perhaps lie in the trash already?
    LookBeforeGivingUp,
    /// H11. A deletion moves the file to the trash whatever it holds, and looks afterwards.
    DeleteThenLook,
    /// H12. After a start, and after a call that failed, the folders are flushed before what stands in them is believed.
    SettleFirst,
    /// H13. A new writer first begins its log, then reads the old ones; an old one looks for a newer log after each
    /// flush too, before anybody is told.
    BeginThenRead,
    /// H14. What lies under a number the log does not know goes to the kept texts.
    KeepStrangers,
    /// H16. One append and its flush at a time: if a flush fails, another one after it says "well" and is not true.
    OneAppendAtATime,
    /// H17. An old writer puts back only what it did not expect to take away.
    PutBackOnlyTheUnknown,
    /// H18. Two writers never write into the same `.part`.
    PartsAreOnesOwn,
    /// H19. While a deletion is being struck out, its page waits: what is typed there then must not build on it.
    PageWaitsForVoid,
}

/// All rules but these.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Rules(u64);

impl Rules {
    pub const ALL: Rules = Rules(0);
    pub fn without(self, rule: Rule) -> Rules {
        Rules(self.0 | 1 << rule as u64)
    }
    pub fn hold(self, rule: Rule) -> bool {
        self.0 & (1 << rule as u64) == 0
    }
}

pub const ALL: &[Rule] = &[
    Rule::StopForANewerLog,
    Rule::FlushTheLog,
    Rule::NumberWhenWhole,
    Rule::FlushTheText,
    Rule::FlushBeforeTheSwap,
    Rule::FlushAfterTheSwap,
    Rule::Look,
    Rule::LookTwice,
    Rule::AlsoAfterARestart,
    Rule::OneEntry,
    Rule::EarlierFirst,
    Rule::NumberTells,
    Rule::WhichVersion,
    Rule::YoungWordsStay,
    Rule::TwiceMeansIt,
    Rule::KeptTexts,
    Rule::LessIsBelievedSlowly,
    Rule::VoidFirst,
    Rule::NeverFlushAgain,
    Rule::LooseAfterwards,
    Rule::KeepFirst,
    Rule::NewLogCountsAlone,
    Rule::BeginBetweenErrands,
    Rule::StrikeBeforeRefusing,
    Rule::RemoveOnlyWhatIsLogged,
    Rule::RefuseByANewFile,
    Rule::TriedGoesAlong,
    Rule::GoOnWithoutRoom,
    Rule::FlushWhatWasRead,
    Rule::TriedOnce,
    Rule::NumbersOfFilesCount,
    Rule::EmptyIsNoVersion,
    Rule::FirstTimeIsNoSecond,
    Rule::DroppedDeletionKeeps,
    Rule::DeletionFirst,
    Rule::FirstReadingIsBelieved,
    Rule::VoidIsOneLine,
    Rule::WaitForTheOldWriter,
    Rule::FlushWhatIsTakenIn,
    Rule::BroughtBackComesBack,
    Rule::PiecesAreNoVersion,
    Rule::HisOldLinesAreKept,
    Rule::PageTells,
    Rule::LookAndErrandAgree,
    Rule::TriedPutsNothingThere,
    Rule::NobodyTakesAway,
    Rule::MarkOfTheDrawer,
    Rule::RenamesTear,
    Rule::OtherNameFirst,
    Rule::OwnHalfIsNoVersion,
    Rule::FlushWhereItStandsFirst,
    Rule::ActsAreNotStruckHalf,
    Rule::FlushTheLogsName,
    Rule::FlushBothFolders,
    Rule::TriedBeforeTheLook,
    Rule::LookBeforeGivingUp,
    Rule::DeleteThenLook,
    Rule::SettleFirst,
    Rule::BeginThenRead,
    Rule::KeepStrangers,
    Rule::OneAppendAtATime,
    Rule::PutBackOnlyTheUnknown,
    Rule::PartsAreOnesOwn,
    Rule::PageWaitsForVoid,
];
