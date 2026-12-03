page-write-busy = Tine is still finishing another change to { $scope ->
    [graph] the graph
   *[pages] these pages
    }{ $operation ->
    [unnamed] { "" }
   *[named] , so { $operation ->
        [rename] the rename
       *[other] { $operation }
    } did not start
    }. Try again in a moment.
page-write-unsaved = “{ $page }” has changes Tine could not save{ $mentions ->
    [1] , and they mention “{ $from }”
   *[other] { "" }
    }. Save or discard them, then { $operation ->
    [rename] try the rename again
   *[other] try again
    }.
