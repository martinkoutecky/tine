module today {
  // D=1,2. A path is 10*day + claimant. 0 means no selection.
  var s: {wall:int, shown:int, popup:int, picked:int, disk:int, index:int,
          held:int, landed:int, pending:bool, saved:int, format:int, writes:int}
  action init = s' = {wall:1,shown:1,popup:0,picked:0,disk:1,index:1,
                       held:0,landed:0,pending:false,saved:0,format:1,writes:0}
  action jump = s' = s.with("wall",3-s.wall)
  action publish = s' = s.with("shown",s.wall)
  action showGrid = s' = s.with("popup",s.wall)
  action selectDay = all { s.picked == 0, not(s.pending), s.saved == 0,
    s' = s.with("picked",s.wall) }
  action changeFormat = s' = s.with("format",3-s.format)
  action replaceFile = s' = s.with("disk",3-s.disk)
  action reindex = s' = s.with("index",s.disk)
  // Abstract successful journalDay response. No window choice from the index.
  action admit = all { s.picked != 0, not(s.pending), s.saved == 0,
    s' = s.with("held",10*s.picked+s.disk) }
  action insert = all { s.held != 0, s.held == 10*s.picked+s.disk, not(s.pending),
    s' = s.with("landed",s.held).with("pending",true) }
  action evict = s' = s.with("held",0)
  // The host proof is an input. Failure or no watch cannot imply success.
  action prove = all { s.pending, s.landed != 0, s.held == s.landed,
    s' = s.with("saved",s.landed).with("writes",s.writes+1).with("pending",false).with("held",0) }
  action restartView = s' = s.with("shown",s.wall).with("picked",0).with("popup",0).with("landed",0).with("held",0)
  action again = s' = s
  val safe = (s.landed == 0 or s.landed / 10 == s.picked) and s.writes <= 1
    and (s.saved == 0 or s.writes == 1) and (s.saved == 0 or s.picked == 0 or s.saved / 10 == s.picked)
    and (s.saved == 0 or s.landed == 0 or s.saved == s.landed)
  action step = any {jump,publish,showGrid,selectDay,changeFormat,replaceFile,reindex,admit,insert,evict,prove,restartView,again}
  run replacedAfterInsertTest = init.then(selectDay).then(admit).then(insert).then(replaceFile)
    .then(prove).expect(s.saved == 11 and safe)
  run gapTest = init.then(showGrid).then(jump).then(selectDay).expect(s.picked == 2 and s.shown == 1)
    .then(publish).expect(s.popup == 1 and s.shown == 2).then(jump).then(admit).then(insert).then(prove).expect(s.saved == 21 and safe)
  run retryTest = init.then(selectDay).then(changeFormat).then(jump).then(admit).then(insert).then(again).then(prove)
    .then(again).expect(s.saved == 11 and s.writes == 1 and safe)
  run staleTest = init.then(selectDay).then(admit).then(replaceFile).expect(s.held == 11 and s.disk != s.index)
    .then(evict).then(reindex).then(admit).then(insert).then(prove).expect(s.saved == 12 and safe)
  run pendingTest = init.then(selectDay).then(admit).then(insert).then(restartView).then(jump).then(again)
    .expect(s.pending and s.landed == 0 and s.writes == 0 and safe)
  run storedTest = init.then(selectDay).then(admit).then(insert).then(prove).then(restartView).then(again)
    .expect(s.saved == 11 and s.writes == 1 and safe)
}
