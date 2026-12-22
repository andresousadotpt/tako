(atx_heading (inline) @title)
(setext_heading (paragraph) @title)

[
  (atx_h1_marker)
  (atx_h2_marker)
  (atx_h3_marker)
  (atx_h4_marker)
  (atx_h5_marker)
  (atx_h6_marker)
  (setext_h1_underline)
  (setext_h2_underline)
  (list_marker_plus)
  (list_marker_minus)
  (list_marker_star)
  (list_marker_dot)
  (list_marker_parenthesis)
  (thematic_break)
  (block_continuation)
  (block_quote_marker)
  (fenced_code_block_delimiter)
  (info_string)
] @punctuation.list_marker

[
  (indented_code_block)
  (link_title)
] @text.literal

(link_label) @link_text
(link_destination) @link_uri
(backslash_escape) @string.escape
