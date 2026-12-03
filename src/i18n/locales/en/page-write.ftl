page-write-busy = Tine is still finishing another change to { $scope ->
    [graph] the graph
    [page] “{ $page }”
   *[pages] these pages
    }{ $operation ->
    [unnamed] { "" }
   *[named] , so { $operation ->
        [rename] the rename
        [delete] the delete
       *[other] { $operation }
    } did not start
    }. Try again in a moment.
page-write-unsaved = { $scope ->
    [window] The window
   *[page] “{ $page }”
    } has changes Tine could not save{ $mentions ->
    [1] , and they mention “{ $from }”
   *[other] { "" }
    }. Save or discard them{ $location ->
    [app] { " in the app" }
   *[other] { "" }
    }, then { $operation ->
    [rename] try the rename again
    [delete] try the delete again
   *[other] try again
    }.
