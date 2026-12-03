page-write-busy = Tine 仍在完成对{ $scope ->
    [graph] 图谱
    [page] “{ $page }”
   *[pages] 这些页面
    }的另一项更改{ $operation ->
    [unnamed] { "" }
   *[named] ，因此{ $operation ->
        [rename] 重命名
        [delete] 删除
       *[other] { $operation }
    }尚未开始
    }。请稍后重试。
page-write-unsaved = { $scope ->
    [window] 此窗口
   *[page] “{ $page }”
    }有 Tine 无法保存的更改{ $mentions ->
    [1] ，且其中引用了“{ $from }”
   *[other] { "" }
    }。请先{ $location ->
    [app] 在应用中
   *[other] { "" }
    }保存或放弃这些更改，再{ $operation ->
    [rename] 重试重命名
    [delete] 重试删除
   *[other] 重试
    }。
