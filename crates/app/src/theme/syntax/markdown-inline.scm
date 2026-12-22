((strong_emphasis) @emphasis.strong
  (#set! highlight.allow-overlap))

((emphasis) @emphasis
  (#set! highlight.allow-overlap))

((code_span) @text.literal
  (#set! highlight.allow-overlap))

([
  (link_label)
  (link_text)
  (image_description)
] @link_text
  (#set! highlight.allow-overlap))

([
  (link_destination)
  (uri_autolink)
] @link_uri
  (#set! highlight.allow-overlap))

([
  (emphasis_delimiter)
  (code_span_delimiter)
] @punctuation.list_marker
  (#set! highlight.allow-overlap))
