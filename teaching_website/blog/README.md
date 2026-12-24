# Vectrune Journal (`teaching_website/blog`)

Powered by the [`vectrune-blog`](https://github.com/davethomas11/vectrune-blog) add-on (declared in `teaching_website/vectrune.toml`) and built with Vectrune 0.4.1's native `.vect` document APIs.

## Writing a post

1. Edit a Markdown file in `teaching_website/blog/posts/`, or open the offline Rune-Web editor:

   ```sh
   vectrune ../vectrune-blog/editor/editor.rune -o html > desk.html
   ```

   Open `desk.html` in your browser to draft offline, then download the `.md` file into `teaching_website/blog/posts/`.
2. Keep `draft: true` while writing. Flip to `draft: false` with a UTC date (`YYYY-MM-DD`) or RFC 3339 timestamp when ready to publish.
3. Preview the full site (including `/blog/`) locally:

   ```sh
   python3 teaching_website/build_site.py --binary target/debug/vectrune --output _site --serve
   ```

   Then open `http://127.0.0.1:8000/blog/`.

## Theme & configuration

Edit `teaching_website/blog/site.rune` (`@Site` and `@Style/journal`). Preview just the theme layout with:

```sh
vectrune teaching_website/blog/site.rune -o html > theme.html
```
