# Vitral: minimal redesign

Objective: a look clearly different from the glass one, and next/previous that always answer. Branch: `feat/multiplatform-platform-layer`. Delivery: ask-on-risk. Tests: `cargo test --locked --workspace` in MSYS2 UCRT64.

## Specs

- S1. "los botones de pasar al siguiente no funcionan. Los botones en la interfaz, porque si lo cambio por la playlist sí funciona, y las flechas del teclado solo sirven para correr el video para adelante y para atrás, que eso está perfecto." The arrow keys stay as they are.
- S2. "todo lo de velocidad y eso que me dijiste no se ve": speed and subtitles are in sight while a video plays.
- S3. "no me sale para continuar viendo o empezar a ver": the home page shows it, and it is easy to reach from a file opened in Explorer.
- S4. "un rediseño visual un poco más interesante, minimalista. [...] lo dejo a tu criterio, pero que sea algo distinto a lo que tenemos hoy en día" and "quiero que el rediseño visual sea más brusco".

Design (assumption, left to the agent): picture from edge to edge, no glass panes, black and white with one coral accent, controls in one row on the left, a cover-sized feature on the home page.
- S5: "todo caiga dentro del reproductor y se adapte al tamaño que tiene la ventana en ese momento"; "no salgan hacia afuera".

## Tasks

- T1. Next and previous go around the list and name the file (S1). Inline. Done, `7ab9e25`; test `the_buttons_go_around_the_list`.
- T2. Player, home and music pages in the new look (S2-S4). Inline. Done; test `the_file_shown_large_is_not_repeated_below`.
- T3. Check in the running app, docs, install checked outside the desktop app's private folders. Inline. Pending.
- T4 (S1). Inline. Done, `f59b6a5`; clicks with the bars hidden: 0/5 before, 5/5 after.
- T5 (S5). Inline. Done; tests `panels_stay_whole_inside_a_window_of_any_size`, `a_panel_that_fits_keeps_its_size_next_to_its_button`.
- T6 (S5). Inline. Review follow-ups on `133a0de`. Done; tests `a_hint_is_drawn_over_every_panel`, `a_press_outside_only_closes_the_panel`, `only_one_panel_is_open_at_a_time`, `a_choice_is_picked_once_and_only_by_the_user`.

## Log

- L1 (2026-12-23), user, verbatim: "Bueno, acabo de abrir Vitral y no me sale nada de los cambios que hiciste, no me sale la nueva interfaz, no me sale para continuar viendo o empezar a ver, así que no sé qué es lo que hiciste. Y quiero que el rediseño visual sea más brusco. Ni siquiera me di cuenta que ni siquiera cuando estoy viendo un video los botones de pasar al siguiente no funcionan. Los botones en la interfaz, porque si lo cambio por la playlist sí funciona, y las flechas del teclado solo sirven para correr el video para adelante y para atrás, que eso está perfecto. Pero todo lo de velocidad y eso que me dijiste no se ve, y quiero que hagas un rediseño visual un poco más interesante, minimalista. Quiero que cambies el diseño visual, así que lo dejo a tu criterio, pero que sea algo distinto a lo que tenemos hoy en día."
- L2: the installed program was the new one. The user opened files from Explorer, which never shows the home page, and was on the last video of the folder, where next did nothing and said nothing.
- L3: with the real mouse on the installed version, next went from the first video to the second and the third, and on the last one did nothing. An earlier run missed two clicks on next while another program's dialog was in front; it did not happen again.
- L4: posted clicks cannot judge a button: Windows adds motion without a pressed button, which makes GTK cancel the click. Use the real mouse.
- L5 (2026-12-23, user): "También quiero que hagas que todos los apartados que se muestren se adapten al tamaño de la pantalla [...] tocaste el botón de velocidad y se salió de la casilla de la pantalla del reproductor [...] quiero que todo caiga dentro del reproductor y se adapte al tamaño que tiene la ventana en ese momento [...] y no salgan hacia afuera."
- L6: GTK popovers and tooltips are windows of their own on Windows. They were replaced by children of the window (`src/ui/popups.rs`).
- L7 (2026-12-23): the user had `133a0de` reviewed (approved, eight advisories) and asked to fix them. RED seen for the hints behind the panels and for the press that went through. `Options::button` stays: it is in use. libadwaita 1.7 comes in the package.
- L8: packaged build against the installed one. Pause pressed with the menu open: paused before, only closes the menu now; the gear still opens with one press from the menu. The hint of H was hidden before and shows now.
