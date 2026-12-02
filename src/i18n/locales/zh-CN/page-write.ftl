page-write-busy = Tine 仍在完成对{ $scope ->
    [graph] 图谱
   *[pages] 这些页面
    }的另一项更改{ $operation ->
    [unnamed] { "" }
   *[named] ，因此{ $operation ->
        [rename] 重命名
       *[other] { $operation }
    }尚未开始
    }。请稍后重试。
page-write-unsaved = “{ $page }”有 Tine 无法保存的更改{ $mentions ->
    [1] ，且其中引用了“{ $from }”
   *[other] { "" }
    }。请先保存或放弃这些更改，再{ $operation ->
    [rename] 重试重命名
   *[other] 重试
    }。
