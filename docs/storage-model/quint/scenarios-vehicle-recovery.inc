  // Five pages: two disjoint moves (0 to 2, 1 to 3) and one shared link page (4), as a namespace rename makes them.
  action noop = all { s' = s, g' = g }
  action vehicleLoad = extWriteD(4, 1, true).then(vehicleLoadAll)
  action vehicleLoadAll = load(0).then(load(1)).then(load(2)).then(load(3)).then(load(4))
  action vehicleSave(p: int): bool = flush(p).then(check).then(rename).then(dirSync(true))
  action vehicleRemove(p: int): bool = flushDel(p).then(check).then(rename).then(dirSync(true))
  action vehicleOpen(p: int): bool = wOpen(p).then(deliverUp(true)).then(wRecv(p))
  action vehicleDiscard(p: int): bool = wDiscard(p).then(deliverUp(true)).then(wRecv(p))
  action vehicleApply = opApplyMoves(Map(0 -> ABSENT, 1 -> ABSENT, 2 -> 1, 3 -> 2, 4 -> 3),
    Map(0 -> 1, 1 -> 2, 2 -> ABSENT, 3 -> ABSENT, 4 -> opCur(s, 4)), Map(2 -> 0, 3 -> 1))
  action vehicleOverlap = opApplyMoves(Map(0 -> ABSENT, 2 -> 1, 3 -> 1),
    Map(0 -> 1, 2 -> ABSENT, 3 -> ABSENT), Map(2 -> 0, 3 -> 0))
  action vehicleRuns = vehicleLoad.then(vehicleApply)
  action vehicleCut = vehicleRuns.then(crash)
  val vehicleSafe = guarantee and orderHolds and renameResolves and draftOwner and retainedRecords and disjointMoves
  action vehicleResave(p: int): bool = (if (s.pages.get(p).base == s.disk.get(p)) noop else observe(p)).then(vehicleSave(p))
  action vehicleFinish = vehicleResave(2).then(vehicleResave(3)).then(if (s.pages.get(4).held) vehicleResave(4) else noop)
    .then(vehicleRemove(1)).then(vehicleRemove(0))
    .then(draftSync(4))
  val vehicleRunning = s.gates.length() == 1 and gated(s, 0) and gated(s, 1) and gated(s, 4)
  val vehicleFinished = s.ops == List() and s.gates == List() and s.disk.get(0) == ABSENT and s.disk.get(1) == ABSENT
    and s.disk.get(2) == 1 and s.disk.get(3) == 2 and s.disk.get(4) == 3
  val vehicleStopped = noMoves and s.gates == List() and s.disk.get(0) == 1 and s.disk.get(1) == 2
    and s.disk.get(4) == 1 and s.drafts.get(4) == NODRAFT and s.drafts.get(0) == NODRAFT and s.drafts.get(1) == NODRAFT

  run ownVehicleRejectsOverlappingMoves = init.then(vehicleLoad).expect(vehicleSafe).then(vehicleOverlap.fail())
  run ownVehicleOrdersBeforeIndependentRemovals = init.then(vehicleRuns).then(vehicleSave(2))
    .expect(gated(s, 4) and gated(s, 0)).then(vehicleSave(3)).expect(gated(s, 0))
    .then(vehicleSave(4)).then(vehicleRemove(1)).then(vehicleRemove(0)).expect(vehicleSafe and s.gates == List())
    .then(draftSync(0)).expect(s.ops == List() and PAGES.forall(p => s.drafts.get(p) == NODRAFT) and vehicleSafe)
  run ownVehicleFinishes = init.then(vehicleCut).then(launch).expect(vehicleRunning and vehicleSafe).then(vehicleFinish)
    .expect(vehicleFinished and vehicleSafe)
  run ownVehicleFinishesAfterCuts = init.then(vehicleCut).then(launch).then(vehicleSave(2)).then(crash).then(launch)
    .expect(vehicleRunning and vehicleSafe).then(vehicleResave(2)).then(vehicleSave(3)).then(crash).then(launch).then(vehicleResave(2))
    .then(vehicleResave(3)).then(vehicleSave(4)).then(vehicleRemove(1)).then(crash).then(launch).expect(gated(s, 0) and vehicleSafe)
    .then(vehicleResave(2)).then(vehicleResave(3)).then(vehicleRemove(0)).then(draftSync(4))
    .expect(vehicleFinished and vehicleSafe)
  run ownVehicleFinishesAfterPower = init.then(vehicleCut).then(launch).then(vehicleSave(2)).then(vehicleSave(3)).then(vehicleSave(4))
    .then(flushDel(1)).then(check).then(rename).then(powerK(Set(2))).then(launch).then(vehicleFinish).expect(vehicleFinished and vehicleSafe)
  // One place taken: nothing of the operation is done.
  run ownVehicleStopsWhole = init.then(vehicleCut).then(extWrite(3, 1)).then(launch)
    .expect(vehicleStopped and s.disk.get(2) == ABSENT and s.disk.get(3) == 1 and vehicleSafe)
  // Taken after the first new page was written, before a start or after it.
  run ownVehicleStopsAfterFirst = init.then(vehicleRuns).then(vehicleSave(2)).then(crash).then(extWrite(3, 1)).then(launch)
    .expect(vehicleStopped and s.disk.get(2) == 1 and s.drafts.get(2) == NODRAFT and vehicleSafe)
  run ownVehicleTakenMeanwhile = init.then(vehicleCut).then(launch).then(vehicleSave(2)).then(extWrite(3, 1)).then(flush(3)).then(check)
    .expect(s.pages.get(3).conflict and vehicleRunning and s.disk.get(0) == 1 and s.disk.get(1) == 2 and s.disk.get(4) == 1 and vehicleSafe)
    .then(crash).then(launch).expect(vehicleStopped and s.disk.get(2) == 1 and s.disk.get(3) == 1 and vehicleSafe)
  run ownVehicleSecondFails = init.then(vehicleCut).then(launch).then(vehicleSave(2)).then(flush(3)).then(saveFail)
    .expect(vehicleRunning and s.disk.get(3) == ABSENT and vehicleSafe).then(vehicleSave(3)).then(vehicleSave(4)).then(vehicleRemove(1))
    .then(vehicleRemove(0)).then(draftSync(4)).expect(vehicleFinished and vehicleSafe)
  // Stopped with one old page changed elsewhere: only its new page's text is on no other page.
  run ownVehicleStopsWithChangedOld = init.then(vehicleCut).then(extWrite(3, 1)).then(extWrite(1, 3)).then(launch)
    .expect(s.pages.get(3).buf == 2 and s.drafts.get(3).bytes == 2 and not(s.pages.get(2).held) and s.disk.get(1) == 3 and vehicleSafe)
  run ownVehicleGivenUpWhole = init.then(vehicleRuns).then(vehicleOpen(2)).then(vehicleDiscard(2))
    .expect(s.gates == List() and PAGES.forall(p => clean(s.pages.get(p)) and s.pages.get(p).buf == s.disk.get(p)) and vehicleSafe)
  // Given up after the other new page was written: that one stays, beside its old page.
  run ownVehicleGivenUpAfterFirst = init.then(vehicleRuns).then(vehicleSave(2)).then(vehicleOpen(3)).then(vehicleDiscard(3))
    .expect(s.gates == List() and s.pages.get(4).buf == 1 and s.pages.get(0).buf == 1 and s.disk.get(2) == 1 and vehicleSafe)
  // Another new page's text stays when its old page no longer holds it.
  run ownVehicleGivenUpKeepsText = init.then(vehicleRuns).then(extWrite(1, 3)).then(vehicleOpen(2)).then(vehicleDiscard(2))
    .expect(s.pages.get(3).buf == 2 and s.pages.get(3).risk and s.pages.get(1).buf == 3 and vehicleSafe)
  // Nor when its old page's file is gone: that page holds no text.
  action vehicleGivenUpGone = vehicleRuns.then(extWrite(1, ABSENT)).then(observe(1)).then(vehicleOpen(2)).then(vehicleDiscard(2))
  run ownVehicleGivenUpOldGone = init.then(vehicleGivenUpGone).expect(s.pages.get(3).buf == 2 and s.pages.get(3).risk and vehicleSafe)
    .then(vehicleSave(3)).expect(s.disk.get(3) == 2 and s.disk.get(0) == 1 and s.pages.get(4).buf == 1 and vehicleSafe)
  // The operation changed a text it moves (a link to itself, a merge): the old page still has its own, so that one goes,
  // at a start as while Tine runs.
  action vehicleChanges(old3: int): bool = extWriteD(4, 1, true).then(extWriteD(3, old3, true)).then(vehicleLoadAll)
    .then(opApplyMoves(Map(0 -> ABSENT, 1 -> ABSENT, 2 -> 1, 3 -> 3, 4 -> 3),
      Map(0 -> 1, 1 -> 2, 2 -> ABSENT, 3 -> old3, 4 -> 1), Map(2 -> 0, 3 -> 1)))
  val vehicleOnlyOld = s.gates == List() and noMoves and s.disk.get(0) == 1 and s.disk.get(1) == 2 and s.disk.get(4) == 1
    and (not(s.pages.get(3).held) or clean(s.pages.get(3))) and (not(s.pages.get(4).held) or clean(s.pages.get(4)))
  run ownVehicleStopsMerged = init.then(vehicleChanges(1)).then(crash).then(extWrite(2, 3)).then(launch)
    .expect(vehicleOnlyOld and s.disk.get(3) == 1 and s.drafts.get(3) == NODRAFT and vehicleSafe)
  run ownVehicleGivenUpMerged = init.then(vehicleChanges(1)).then(vehicleOpen(2)).then(vehicleDiscard(2)).then(draftSync(4))
    .expect(vehicleOnlyOld and s.disk.get(3) == 1 and s.drafts.get(3) == NODRAFT and vehicleSafe)
  // Nor when text was typed there: it waits to replace that text, or did.
  action vehicleTypedOld = vehicleRuns.then(vehicleOpen(1)).then(wEdit(1, 3)).then(wSend(1)).then(deliverUp(true)).then(wRecv(1))
  action vehicleGiveUpFirst = vehicleOpen(2).then(vehicleDiscard(2))
  val vehicleBoth = s.pages.get(3).buf == 2 and s.pages.get(3).risk and s.pages.get(1).buf == 3 and s.pages.get(4).buf == 1
  run ownVehicleGivenUpOldTyped = init.then(vehicleTypedOld).then(vehicleGiveUpFirst).expect(vehicleBoth and vehicleSafe)
    .then(vehicleSave(1)).then(vehicleSave(3)).expect(s.disk.get(1) == 3 and s.disk.get(3) == 2 and s.disk.get(0) == 1 and vehicleSafe)
  run ownVehicleGivenUpOldSaved = init.then(vehicleTypedOld).then(vehicleSave(1)).then(vehicleGiveUpFirst)
    .expect(s.pages.get(3).buf == 2 and s.pages.get(3).risk and s.disk.get(1) == 3 and vehicleSafe)
  run ownVehicleGivenUpOldTypedCut = init.then(vehicleTypedOld).then(vehicleGiveUpFirst).then(draftSync(1))
    .then(crash).then(launch).expect(s.pages.get(3).buf == 2 and s.pages.get(1).buf == 3 and vehicleSafe)
  // The key was on its way: the old page's file keeps its text, and the user is asked.
  run ownVehicleGivenUpOldLate = init.then(vehicleRuns).then(vehicleOpen(1)).then(vehicleOpen(2)).then(wEdit(1, 3)).then(wDiscard(2))
    .then(deliverUp(true)).then(wRecv(2)).then(wSend(1)).then(deliverUp(true))
    .expect(s.pages.get(1).buf == 3 and s.pages.get(1).conflict and s.disk.get(1) == 2 and s.pages.get(3).buf == ABSENT and vehicleSafe)
  // A page the operation makes without an old page is no link: stopped or not, it is written.
  run ownVehicleStopsButMakes = init.then(vehicleLoadAll).then(vehicleApply).then(crash).then(extWrite(3, 1)).then(launch)
    .expect(noMoves and s.disk.get(2) == ABSENT and s.pages.get(4).base == ABSENT and vehicleSafe)
    .then(vehicleSave(4)).expect(s.disk.get(4) == 3 and s.disk.get(0) == 1 and s.disk.get(1) == 2 and vehicleSafe)

  run mMOverlapMoves = init.then(if (MUTANT == "MOverlapMoves") vehicleLoad.then(vehicleOverlap) else noop).expect(disjointMoves)
  run mMGiveUpGone = init.then(vehicleGivenUpGone).expect(s.pages.get(3).buf == 2)
  run mMKeepsNew = init.then(vehicleChanges(1)).then(crash).then(extWrite(2, 3)).then(launch).expect(vehicleOnlyOld)
  run mMGiveUpTyped = init.then(vehicleTypedOld).then(vehicleGiveUpFirst).expect(vehicleBoth)
  run mMSettleAny = init.then(vehicleCut).then(extWrite(3, 1)).then(launch).expect(vehicleStopped)
