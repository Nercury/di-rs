//! The minimal minijinja binary: one template containing the page and the
//! fragments the hooks would contribute, written inline, rendered with the
//! same context. Prints byte-identical output to the hooks binaries.
#![forbid(unsafe_code)]

const PAGE: &str = r#"<!doctype html>
<html>
<head>
<title>{{ post.title }}</title>
<link rel="stylesheet" href="/static/blog.css">
<link rel="stylesheet" href="/static/comments.css">
<link rel="stylesheet" href="/static/related.css">
</head>
<body>
<article>
<h1>{{ post.title }}</h1>
<p>{{ post.body }}</p>
</article>
<aside>
<section class="author">Written by {{ post.author }}</section>
<section class="newsletter newsletter-{{ layout }}">Subscribe for new posts</section>
<section class="comments-compact" data-slot="blog.post.sidebar/comments">{% for c in post.comments %}{{ c.author }}: {{ c.text }}{% if not loop.last %} | {% endif %}{% endfor %}</section>
<section class="related"><h2>Related</h2><ul>{% for r in post.related %}<li>{{ r }}</li>{% endfor %}</ul></section>
<section class="recent-comments">Recent: {% for c in post.comments %}{{ c.author }}{% if not loop.last %}, {% endif %}{% endfor %}</section>
</aside>
</body>
</html>"#;

fn main() {
    let mut env = minijinja::Environment::new();
    env.add_template("page.html", PAGE).expect("valid template");
    let ctx = minijinja::context! { layout => "sidebar", ..app_config::page_context() };
    let html = env
        .get_template("page.html")
        .and_then(|t| t.render(ctx))
        .expect("renders");
    println!("{html}");
}
