/* PlatynUI GTK 2 test application (C).
 *
 * The GTK 2 row of the fixture technology matrix (dev-docs/testing-strategy.md §5): the
 * blueprint's core-tier catalog (§5.1) plus the extended tier's slider, progress bar and
 * tab control, under the canonical names, built from GTK 2's standard widgets. GTK 2
 * reaches AT-SPI through its GAIL module and the AT-SPI bridge module, which GTK loads
 * only when GTK_MODULES names them; every catalog name is set on the widget's ATK object.
 *
 * It is C because no maintained Python 3 binding supports GTK 2. It runs on the RHEL 8
 * lane (tests/acceptance/gtk2, profile real-rhel8), whose session builds it with make.
 *
 * Usage:
 *   GTK_MODULES=gail:atk-bridge build/platynui-test-app-gtk2 [--title TEXT] [--app-id ID]
 *       [--auto-close SECONDS] [--open-modal]
 */

#include <gtk/gtk.h>

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define DEFAULT_TITLE "PlatynUI GTK2 TestApp"
#define DEFAULT_APP_ID "org.platynui.test.gtk2"
#define USAGE "usage: platynui-test-app-gtk2 [--title TEXT] [--app-id ID] [--auto-close SECONDS] [--open-modal]"

#define MAIN_WIDTH 900
#define MAIN_HEIGHT 700
#define DIALOG_WIDTH 420
#define DIALOG_HEIGHT 300

typedef struct {
    const char *title;
    const char *app_id;
    unsigned auto_close;
    gboolean open_modal;
} Options;

/* The observables every catalog action reports to. */
static GtkWidget *status_label;
static GtkWidget *last_action_label;
static unsigned clicks;

/* --- command line ------------------------------------------------------------------- */

static void usage_error(const char *message, const char *argument) {
    fprintf(stderr, "%s\nerror: %s: %s\n", USAGE, message, argument);
    exit(2);
}

/* Parses the command line before GTK starts, so an invalid argument fails before any
 * window exists. */
static Options parse_args(int argc, char **argv) {
    Options options = {DEFAULT_TITLE, DEFAULT_APP_ID, 0, FALSE};
    for (int i = 1; i < argc; i++) {
        const char *arg = argv[i];
        if (strcmp(arg, "--help") == 0 || strcmp(arg, "-h") == 0) {
            printf("%s\n", USAGE);
            exit(0);
        } else if (strcmp(arg, "--open-modal") == 0) {
            options.open_modal = TRUE;
        } else if (strcmp(arg, "--title") == 0 || strcmp(arg, "--app-id") == 0 ||
                   strcmp(arg, "--auto-close") == 0) {
            if (i + 1 >= argc) {
                usage_error("argument needs a value", arg);
            }
            const char *value = argv[++i];
            if (strcmp(arg, "--title") == 0) {
                options.title = value;
            } else if (strcmp(arg, "--app-id") == 0) {
                options.app_id = value;
            } else {
                char *end = NULL;
                errno = 0;
                long seconds = strtol(value, &end, 10);
                if (errno != 0 || end == value || *end != '\0' || seconds < 0) {
                    usage_error("--auto-close needs a number of seconds", value);
                }
                options.auto_close = (unsigned)seconds;
            }
        } else {
            usage_error("unrecognized argument", arg);
        }
    }
    return options;
}

/* --- names and observables ------------------------------------------------------------ */

/* Gives `widget` its canonical accessible name through its ATK object. */
static GtkWidget *named(GtkWidget *widget, const char *ident) {
    atk_object_set_name(gtk_widget_get_accessible(widget), ident);
    return widget;
}

/* A label that names itself by its text (status and last-action observables). */
static void set_labelled(GtkWidget *label, const char *text) {
    gtk_label_set_text(GTK_LABEL(label), text);
    named(label, text);
}

static void report(const char *ident) {
    char *text = g_strdup_printf("last-action-%s", ident);
    set_labelled(last_action_label, text);
    g_free(text);
}

static void on_button_basic(GtkButton *button G_GNUC_UNUSED, gpointer data G_GNUC_UNUSED) {
    clicks++;
    char *text = g_strdup_printf("status-label-clicks-%u", clicks);
    set_labelled(status_label, text);
    g_free(text);
}

static void on_radio_toggled(GtkToggleButton *radio, gpointer data G_GNUC_UNUSED) {
    if (gtk_toggle_button_get_active(radio)) {
        report(gtk_button_get_label(GTK_BUTTON(radio)));
    }
}

/* The ident to report travels as a static string, so no ownership is involved. */
static void on_report(GtkWidget *widget G_GNUC_UNUSED, gpointer ident) {
    report((const char *)ident);
}

/* --- menus (an item's label is its canonical name) ---------------------------------------- */

static GtkWidget *menu_item(GtkWidget *menu, const char *ident) {
    GtkWidget *item = named(gtk_menu_item_new_with_label(ident), ident);
    g_signal_connect(item, "activate", G_CALLBACK(on_report), (gpointer)ident);
    gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
    return item;
}

static GtkWidget *submenu_item(GtkWidget *parent, const char *ident, GtkWidget *submenu) {
    GtkWidget *item = named(gtk_menu_item_new_with_label(ident), ident);
    gtk_menu_item_set_submenu(GTK_MENU_ITEM(item), submenu);
    gtk_menu_shell_append(GTK_MENU_SHELL(parent), item);
    return item;
}

static GtkWidget *build_menubar(void) {
    GtkWidget *menubar = named(gtk_menu_bar_new(), "main-menubar");

    GtkWidget *file = gtk_menu_new();
    menu_item(file, "menu-file-new");
    menu_item(file, "menu-file-open");
    menu_item(file, "menu-file-quit");
    submenu_item(menubar, "menu-file", file);

    GtkWidget *edit = gtk_menu_new();
    menu_item(edit, "menu-edit-undo");
    menu_item(edit, "menu-edit-redo");
    GtkWidget *more = gtk_menu_new();
    menu_item(more, "menu-edit-sub-one");
    menu_item(more, "menu-edit-sub-two");
    submenu_item(edit, "menu-edit-more", more);
    submenu_item(menubar, "menu-edit", edit);

    GtkWidget *help = gtk_menu_new();
    menu_item(help, "menu-help-about");
    submenu_item(menubar, "menu-help", help);
    return menubar;
}

static GtkWidget *build_context_menu(void) {
    GtkWidget *menu = named(gtk_menu_new(), "context-menu");
    menu_item(menu, "ctx-cut");
    menu_item(menu, "ctx-copy");
    menu_item(menu, "ctx-paste");
    GtkWidget *more = gtk_menu_new();
    menu_item(more, "ctx-sub-alpha");
    menu_item(more, "ctx-sub-beta");
    submenu_item(menu, "ctx-more", more);
    gtk_widget_show_all(menu);
    return menu;
}

static gboolean on_label_press(GtkWidget *box G_GNUC_UNUSED, GdkEventButton *event, gpointer menu) {
    if (event->button != 3) {
        return FALSE;
    }
    gtk_menu_popup(GTK_MENU(menu), NULL, NULL, NULL, NULL, event->button, event->time);
    return TRUE;
}

/* Wraps `label` in an event box that opens the context menu on a secondary click; a
 * GtkLabel has no input window of its own. */
static GtkWidget *with_context_menu(GtkWidget *label) {
    GtkWidget *box = gtk_event_box_new();
    gtk_container_add(GTK_CONTAINER(box), label);
    g_signal_connect(box, "button-press-event", G_CALLBACK(on_label_press), build_context_menu());
    return box;
}

/* --- catalog controls ------------------------------------------------------------------- */

static GtkWidget *scrolled(GtkWidget *child, int height) {
    GtkWidget *scroller = gtk_scrolled_window_new(NULL, NULL);
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(scroller), GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_size_request(scroller, -1, height);
    gtk_container_add(GTK_CONTAINER(scroller), child);
    return scroller;
}

/* A one-column tree view without headers over `model`. */
static GtkWidget *text_view_of(GtkTreeModel *model, const char *ident) {
    GtkWidget *view = named(gtk_tree_view_new_with_model(model), ident);
    g_object_unref(model);
    gtk_tree_view_set_headers_visible(GTK_TREE_VIEW(view), FALSE);
    gtk_tree_view_append_column(GTK_TREE_VIEW(view),
                                gtk_tree_view_column_new_with_attributes("node", gtk_cell_renderer_text_new(),
                                                                         "text", 0, NULL));
    return view;
}

/* GTK 2 has no list box: the list is a tree view over a list store. */
static GtkWidget *build_list(void) {
    GtkListStore *store = gtk_list_store_new(1, G_TYPE_STRING);
    for (int index = 1; index <= 5; index++) {
        char *ident = g_strdup_printf("list-item-%d", index);
        GtkTreeIter row;
        gtk_list_store_append(store, &row);
        gtk_list_store_set(store, &row, 0, ident, -1);
        g_free(ident);
    }
    return text_view_of(GTK_TREE_MODEL(store), "list-basic");
}

/* Double-click (row activation) toggles a row, the cross-toolkit expansion gesture. */
static void on_row_activated(GtkTreeView *tree, GtkTreePath *path, GtkTreeViewColumn *column G_GNUC_UNUSED,
                             gpointer data G_GNUC_UNUSED) {
    if (gtk_tree_view_row_expanded(tree, path)) {
        gtk_tree_view_collapse_row(tree, path);
    } else {
        gtk_tree_view_expand_row(tree, path, FALSE);
    }
}

static void tree_row(GtkTreeStore *store, GtkTreeIter *parent, GtkTreeIter *row, const char *ident) {
    gtk_tree_store_append(store, row, parent);
    gtk_tree_store_set(store, row, 0, ident, -1);
}

static GtkWidget *build_tree(void) {
    GtkTreeStore *store = gtk_tree_store_new(1, G_TYPE_STRING);
    GtkTreeIter a, a1, a1i, a2, b;
    tree_row(store, NULL, &a, "tree-node-a");
    tree_row(store, &a, &a1, "tree-node-a-1");
    tree_row(store, &a1, &a1i, "tree-node-a-1-i");
    tree_row(store, &a, &a2, "tree-node-a-2");
    tree_row(store, NULL, &b, "tree-node-b");
    GtkWidget *view = text_view_of(GTK_TREE_MODEL(store), "tree-basic");
    g_signal_connect(view, "row-activated", G_CALLBACK(on_row_activated), NULL);
    return scrolled(view, 140);
}

static GtkWidget *build_combo(void) {
    GtkWidget *combo = gtk_combo_box_new_text();
    gtk_combo_box_append_text(GTK_COMBO_BOX(combo), "combo-item-1");
    gtk_combo_box_append_text(GTK_COMBO_BOX(combo), "combo-item-2");
    gtk_combo_box_append_text(GTK_COMBO_BOX(combo), "combo-item-3");
    return named(combo, "combobox-basic");
}

static GtkWidget *build_tabs(void) {
    GtkWidget *notebook = named(gtk_notebook_new(), "tabs-basic");
    const char *tabs[] = {"tab-one", "tab-two"};
    for (size_t i = 0; i < G_N_ELEMENTS(tabs); i++) {
        char *content = g_strdup_printf("%s content", tabs[i]);
        gtk_notebook_append_page(GTK_NOTEBOOK(notebook), gtk_label_new(content), named(gtk_label_new(tabs[i]), tabs[i]));
        g_free(content);
    }
    return notebook;
}

static GtkWidget *left_aligned_label(const char *text) {
    GtkWidget *label = gtk_label_new(text);
    gtk_misc_set_alignment(GTK_MISC(label), 0.0f, 0.5f);
    return label;
}

static void pack(GtkWidget *box, GtkWidget *child) {
    gtk_box_pack_start(GTK_BOX(box), child, FALSE, FALSE, 0);
}

static GtkWidget *build_left_column(void) {
    GtkWidget *column = gtk_vbox_new(FALSE, 8);

    GtkWidget *button = named(gtk_button_new_with_label("button-basic"), "button-basic");
    g_signal_connect(button, "clicked", G_CALLBACK(on_button_basic), NULL);
    pack(column, button);
    status_label = left_aligned_label("");
    set_labelled(status_label, "status-label-clicks-0");
    pack(column, status_label);
    last_action_label = left_aligned_label("");
    set_labelled(last_action_label, "last-action-none");
    pack(column, last_action_label);
    pack(column, named(gtk_check_button_new_with_label("checkbox-basic"), "checkbox-basic"));

    GtkWidget *group = named(gtk_frame_new("groupbox-basic"), "groupbox-basic");
    GtkWidget *radios = gtk_vbox_new(FALSE, 4);
    gtk_container_set_border_width(GTK_CONTAINER(radios), 8);
    GtkWidget *first = named(gtk_radio_button_new_with_label(NULL, "radio-first"), "radio-first");
    GtkWidget *second = named(gtk_radio_button_new_with_label_from_widget(GTK_RADIO_BUTTON(first), "radio-second"),
                              "radio-second");
    g_signal_connect(first, "toggled", G_CALLBACK(on_radio_toggled), NULL);
    g_signal_connect(second, "toggled", G_CALLBACK(on_radio_toggled), NULL);
    pack(radios, first);
    pack(radios, second);
    gtk_container_add(GTK_CONTAINER(group), radios);
    pack(column, group);

    pack(column, named(gtk_entry_new(), "textfield-basic"));
    pack(column, scrolled(named(gtk_text_view_new(), "textarea-basic"), 60));

    pack(column, with_context_menu(named(left_aligned_label("label-basic"), "label-basic")));
    GtkWidget *text = named(left_aligned_label("text-basic"), "text-basic");
    gtk_label_set_selectable(GTK_LABEL(text), FALSE);
    pack(column, text);
    /* A stock icon: GTK 2 carries it, so no icon theme is needed. */
    pack(column, named(gtk_image_new_from_stock(GTK_STOCK_DIALOG_INFO, GTK_ICON_SIZE_DIALOG), "image-basic"));
    return column;
}

static GtkWidget *build_right_column(void) {
    GtkWidget *column = gtk_vbox_new(FALSE, 8);
    pack(column, build_combo());
    pack(column, build_list());
    pack(column, build_tree());
    GtkWidget *slider = named(gtk_hscale_new_with_range(0, 100, 1), "slider-basic");
    gtk_range_set_value(GTK_RANGE(slider), 25);
    pack(column, slider);
    GtkWidget *progress = named(gtk_progress_bar_new(), "progress-basic");
    gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(progress), 0.4);
    pack(column, progress);
    pack(column, build_tabs());
    return column;
}

static GtkWidget *build_main_window(const char *title) {
    GtkWidget *window = named(gtk_window_new(GTK_WINDOW_TOPLEVEL), title);
    gtk_window_set_title(GTK_WINDOW(window), title);
    gtk_window_set_default_size(GTK_WINDOW(window), MAIN_WIDTH, MAIN_HEIGHT);
    g_signal_connect(window, "destroy", G_CALLBACK(gtk_main_quit), NULL);

    GtkWidget *content = gtk_vbox_new(FALSE, 8);
    pack(content, build_menubar());
    GtkWidget *columns = gtk_hbox_new(FALSE, 24);
    gtk_container_set_border_width(GTK_CONTAINER(columns), 12);
    gtk_box_pack_start(GTK_BOX(columns), build_left_column(), FALSE, FALSE, 0);
    gtk_box_pack_start(GTK_BOX(columns), build_right_column(), TRUE, TRUE, 0);
    gtk_box_pack_start(GTK_BOX(content), columns, TRUE, TRUE, 0);
    gtk_container_add(GTK_CONTAINER(window), content);
    return window;
}

/* A dialog titled with its canonical name; its button reports through the main window's
 * last-action label, so only a click really landing on THIS button sets its ident. The
 * dialogs stay open for the whole run: closing one only hides it. */
static GtkWidget *build_dialog(const char *ident, GtkWidget *parent) {
    GtkWidget *dialog = named(gtk_dialog_new(), ident);
    gtk_window_set_title(GTK_WINDOW(dialog), ident);
    gtk_window_set_default_size(GTK_WINDOW(dialog), DIALOG_WIDTH, DIALOG_HEIGHT);
    if (parent != NULL) {
        gtk_window_set_transient_for(GTK_WINDOW(dialog), GTK_WINDOW(parent));
        gtk_window_set_modal(GTK_WINDOW(dialog), TRUE);
    }
    GtkWidget *box = gtk_dialog_get_content_area(GTK_DIALOG(dialog));
    gtk_box_set_spacing(GTK_BOX(box), 8);
    gtk_container_set_border_width(GTK_CONTAINER(box), 12);

    char *label_ident = g_strdup_printf("%s-label", ident);
    pack(box, named(left_aligned_label(parent != NULL ? "Modal dialog" : "Modeless dialog"), label_ident));
    g_free(label_ident);
    /* The button's ident outlives the dialog (it is reported later), so it is never freed. */
    char *button_ident = g_strdup_printf("%s-button", ident);
    GtkWidget *button = named(gtk_button_new_with_label("Click Me"), button_ident);
    g_signal_connect(button, "clicked", G_CALLBACK(on_report), button_ident);
    pack(box, button);
    g_signal_connect(dialog, "delete-event", G_CALLBACK(gtk_widget_hide_on_delete), NULL);
    return dialog;
}

/* --- startup ------------------------------------------------------------------------ */

/* GTK 2 joins the accessibility bus only with GAIL and the AT-SPI bridge loaded. Without
 * GAIL every widget's accessible is a no-op object; the bridge leaves no such trace, so
 * GTK_MODULES must name it. Checked before any window is shown. */
static void require_accessibility_modules(GtkWidget *window) {
    const char *modules = g_getenv("GTK_MODULES");
    gboolean gail = !ATK_IS_NO_OP_OBJECT(gtk_widget_get_accessible(window));
    gboolean bridge = modules != NULL && strstr(modules, "atk-bridge") != NULL;
    if (!gail || !bridge) {
        fprintf(stderr,
                "error: GTK 2's accessibility modules are not loaded (GTK_MODULES=%s), so the app would not "
                "appear on the accessibility bus. Start it with GTK_MODULES=gail:atk-bridge in its environment.\n",
                modules != NULL ? modules : "");
        exit(2);
    }
}

static gboolean on_auto_close(gpointer data G_GNUC_UNUSED) {
    gtk_main_quit();
    return FALSE;
}

int main(int argc, char **argv) {
    Options options = parse_args(argc, argv);
    g_set_prgname(options.app_id);
    gtk_init(NULL, NULL);

    GtkWidget *window = build_main_window(options.title);
    require_accessibility_modules(window);
    GtkWidget *modeless = build_dialog("dialog-modeless", NULL);
    GtkWidget *modal = options.open_modal ? build_dialog("dialog-modal", window) : NULL;

    gtk_widget_show_all(window);
    gtk_widget_show_all(modeless);
    if (modal != NULL) {
        gtk_widget_show_all(modal);
    }
    if (options.auto_close > 0) {
        g_timeout_add_seconds(options.auto_close, on_auto_close, NULL);
    }
    gtk_main();
    return 0;
}
