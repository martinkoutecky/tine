- {{query (and [[Projects/Garden]] (task TODO DOING))}}
- {{query (property rating 5)}}
  query-table:: true
- #+BEGIN_QUERY
  {:title "Open tasks in projects"
   :query [:find (pull ?b [*])
           :where
           [?b :block/marker ?m]
           [(contains? #{"TODO" "LATER"} ?m)]]}
  #+END_QUERY
- {{tine-query @block task = 'DOING'}}
