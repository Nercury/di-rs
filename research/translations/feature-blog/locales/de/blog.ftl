## The blog feature's messages: the base layer. `blog-empty` is missing on
## purpose (check 2: does German fall back to English per message?).

-brand = Blog
blog-title = { -brand }-Beiträge
blog-read-more = Weiterlesen
    .title = Ganzen Beitrag öffnen
blog-comments =
    { $count ->
        [one] Ein Kommentar
       *[other] { $count } Kommentare
    }
blog-published = Veröffentlicht von { $author }
