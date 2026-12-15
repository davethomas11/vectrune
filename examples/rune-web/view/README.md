# Idiomatic HTML in Rune

These small Rune-Web examples use named views. Run one from the repository root:

```sh
vectrune examples/rune-web/view/view.rune
```

Open the address printed by Vectrune. Run the other `.rune` files individually:

- `idiomatic_html_shared_view.rune`: two pages share a view with their own state.
- `idiomatic_html_components.rune`: a view composes components with props.
- `idiomatic_html_loop.rune`: a view repeats elements from page logic.
- `idiomatic_html_actions.rune`: a view invokes a page action.
- `idiomatic_html_import.rune`: a page attaches a view imported from another file.
- `idiomatic_html_braces.rune`: brace-based view and component trees.
- `idiomatic_html_paths.rune`: path-based nodes, markup, and mixed text.
- `idiomatic_html_path_actions.rune`: loops, conditions, attributes, and actions.

Named views can place their tree directly under `@View/name`, or use an explicit
`view:` block as shown in the other examples. Brace trees are an alternative to
the indented form, and can include header attributes such as
`main class="cards" { ... }`. See the [language guide](../../../knowledge/language/core-language.md#brace-trees-and-html-paths)
for the supported brace and path syntax and current limits.

These focused teaching examples use the repository's [MIT license](../../../LICENSE).
