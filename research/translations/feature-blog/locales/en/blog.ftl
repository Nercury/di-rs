## The blog feature's messages: the base layer.

-brand = Blog
blog-title = { -brand } posts
blog-read-more = Read more
    .title = Open the full post
blog-comments =
    { $count ->
        [one] One comment
       *[other] { $count } comments
    }
blog-published = Published by { $author }
blog-empty = No posts yet
