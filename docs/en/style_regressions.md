# Bugs of styles, layout and windows

What already broke once, and what finds it if it comes back. A fixed bug of the interface adds a line here,
with a test or, when a test cannot see it, a short check by hand.

Found in the Git history, `CHANGELOG.md`, the tests and the comments.

## With a test

| What broke | Fixed in | Test |
| --- | --- | --- |
| Menus and lists blinked while the window changed size | `2e719f0` | `what_is_over_the_panels_stays_while_the_window_changes_size`, `the_kept_picture_has_what_floats_over_the_panels` |
| Outside a round corner there was a color that was not the one of the window | `fcaae7a` | `outside_a_round_corner_is_the_window` |
| A long list did not use the free height of the window | `5f0a84b` | `a_long_list_uses_the_free_height_of_the_window` |
| The menu left the side of the logo where it still fit | `33cef77` | `the_menu_is_beside_the_logo_while_it_fits` |
| Translucent windows lost the decoration of the style, or had an opaque layer | `efa3d14` | `rendering_translucent_styles_keep_their_decoration_and_no_opaque_layer`, `patterns_do_not_fade_with_the_window`, `rendering_translucent_tool_panes_keep_the_wall` |
| An opaque panel behind the editor of a translucent window | `b84e9b9` | `plain_alpha_editor_has_no_opaque_backing_panel`, `clear_color_is_transparent_when_translucent_or_backdrop_active` |
| Wrong letters after a change of style | `4dc7e40` | `no_drawing_keeps_the_letters_of_another_style`, `live_style_switch_preserves_visible_text` |
| The frame of the problems covered the PDF | 0.5.0 | `problems_splitter_stays_inside_the_editor_column` |
| Items of the status line ran over each other | `2f275ed` | `status_items_ellipsize_instead_of_overlapping` |
| Dark text over a dark window in Blocks | `f5e6b76` | `layout_regression_settings_contrast` |
| Fast Mode showed the buttons of the compilation | `a379bbb` | `fast_mode_leaves_out_the_buttons_of_the_compilation` |
| The page beside the code was left as code in a narrow window | `5026f7a` | `a_narrow_window_draws_the_page_in_the_text` |

## Kept by a test, without a known commit

| What has to stay | Test |
| --- | --- |
| Each style remembers its options, theme, icons and font | `each_style_keeps_its_own_options`, `each_style_remembers_its_clothes`, `rendering_decorations_are_saved_per_style` |
| Every piece draws in every theme | `every_skin_draws_every_piece_in_every_theme` |
| The open tab of Code meets the editor | `code_tabs_meet_the_editor_on_both_sides` |
| Passing over a tab does not move it | `hover_preserves_tab_rects` |
| Dividers follow the pointer and keep the size on release | `resize_directions_and_pdf_splitter_follow_pointer`, `all_dividers_commit_on_release_at_800x600`, `a_drag_moves_the_edge_with_the_pointer` |
| Every panel fits on every side | `every_panel_fits_on_every_side`, `every_panel_on_every_side_leaves_room_for_the_editor` |
| The status line of TUI fits a narrow window | `narrow_tui_status_keeps_workflow_clear_of_position` |
| The buttons of the window answer while they move | `clicks_are_ready_during_controls_animation` |
| Fields own the keys while they have the focus | `text_fields_own_navigation_clipboard_and_submit_even_with_vim` |
| Menus and dialogs stay opaque in a translucent window | `floating_fill_keeps_labels_opaque` |
| The heads and the side bars fit short and narrow windows | `side_bars_and_titles_fit_short_and_narrow_windows` |

## By hand

| What broke | Fixed in | Check |
| --- | --- | --- |
| The program stopped answering when the backdrop changed | `b84e9b9` | On Windows, change the backdrop between Solid, Acrylic and Mica in Settings, with a style other than TUI |
| Inner windows covered the buttons of the window | `8c27f7c`, `901e60d` | In a small window, open Settings and the table window: the close button still answers |
| The lights of a Mac were large and apart | `dcdd45d` | Choose the Mac buttons in Settings and pass over them: the symbols appear |
| The program did not open when the usual driver failed | `5026f7a` | Needs a machine without DirectX, Vulkan or Metal |
