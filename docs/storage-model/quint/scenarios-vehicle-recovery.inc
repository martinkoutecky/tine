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
  action start(at: int, kind: str, p: int, v: int): bool = launchCut(true, { at: at, kind: kind, p: p, v: v })
  val vehicleSafe = guarantee and orderHolds and renameResolves and draftOwner and retainedRecords and disjointMoves
  val vehicleFinished = noMoves and s.disk.get(0) == ABSENT and s.disk.get(1) == ABSENT and s.disk.get(2) == 1
    and s.disk.get(3) == 2 and s.pages.get(4).buf == 3 and s.pages.get(4).risk
  val vehicleStopped = noMoves and s.gates == List() and s.disk.get(0) == 1 and s.disk.get(1) == 2
    and s.disk.get(4) == 1 and s.drafts.get(4) == NODRAFT and s.drafts.get(0) == NODRAFT and s.drafts.get(1) == NODRAFT

  run ownVehicleRejectsOverlappingMoves = init.then(vehicleLoad).expect(vehicleSafe).then(vehicleOverlap.fail())
  run ownVehicleOrdersBeforeIndependentRemovals = init.then(vehicleRuns).then(vehicleSave(2))
    .expect(gated(s, 4) and gated(s, 0)).then(vehicleSave(3)).expect(gated(s, 0))
    .then(vehicleSave(4)).then(vehicleRemove(1)).then(vehicleRemove(0)).expect(vehicleSafe and s.gates == List())
    .then(draftSync(0)).expect(s.ops == List() and PAGES.forall(p => s.drafts.get(p) == NODRAFT) and vehicleSafe)
  run ownVehicleFinishes = init.then(vehicleCut).then(launch).expect(vehicleFinished and vehicleSafe)
  run ownVehicleFinishesAfterCuts = init.then(vehicleCut).then(start(0, "late", 0, 0)).then(start(1, "crash", 0, 0))
    .then(start(2, "crash", 0, 0)).then(start(2, "late", 0, 0)).then(start(2, "crash", 0, 0)).expect(not(s.alive) and vehicleSafe)
    .then(launch).expect(vehicleFinished and vehicleSafe)
  run ownVehicleFinishesAfterPower = init.then(vehicleCut).then(start(3, "late", 0, 0)).then(powerK(Set(2))).then(launch)
    .expect(vehicleFinished and vehicleSafe)
  // One place taken: nothing of the operation is done.
  run ownVehicleStopsWhole = init.then(vehicleCut).then(extWrite(3, 1)).then(launch)
    .expect(vehicleStopped and s.disk.get(2) == ABSENT and s.disk.get(3) == 1 and vehicleSafe)
  // Taken after the first new page was written, by a crash earlier or by this very start.
  run ownVehicleStopsAfterFirst = init.then(vehicleRuns).then(vehicleSave(2)).then(crash).then(extWrite(3, 1)).then(launch)
    .expect(vehicleStopped and s.disk.get(2) == 1 and s.drafts.get(2) == NODRAFT and vehicleSafe)
  run ownVehicleTakenMeanwhile = init.then(vehicleCut).then(start(1, "write", 3, 1))
    .expect(vehicleStopped and s.disk.get(2) == 1 and s.disk.get(3) == 1 and vehicleSafe)
  run ownVehicleSecondFails = init.then(vehicleCut).then(start(1, "fail", 0, 0))
    .expect(vehicleStopped and s.disk.get(2) == 1 and s.disk.get(3) == ABSENT and vehicleSafe)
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
  // A page the operation makes without an old page is no link: stopped or not, it is written.
  run ownVehicleStopsButMakes = init.then(vehicleLoadAll).then(vehicleApply).then(crash).then(extWrite(3, 1)).then(launch)
    .expect(noMoves and s.disk.get(2) == ABSENT and s.pages.get(4).base == ABSENT and vehicleSafe)
    .then(vehicleSave(4)).expect(s.disk.get(4) == 3 and s.disk.get(0) == 1 and s.disk.get(1) == 2 and vehicleSafe)

  run mMOverlapMoves = init.then(if (MUTANT == "MOverlapMoves") vehicleLoad.then(vehicleOverlap) else noop).expect(disjointMoves)
  run mMSettleAny = init.then(vehicleCut).then(extWrite(3, 1)).then(launch).expect(s.disk.get(2) == ABSENT)
