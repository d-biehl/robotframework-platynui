package platynui.agent;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;

import java.util.List;
import javax.swing.JList;
import javax.swing.JMenu;
import javax.swing.JMenuItem;
import org.junit.jupiter.api.Test;

/**
 * A menu's entries are listed where they are shown, and nowhere with a wrong place on screen.
 *
 * <p>A {@code JMenu} has no child components, and its accessible children are the very
 * {@code JMenuItem}s that its popup menu holds. While the menu is open, the popup shows them in the
 * window's layered pane, and they are listed there only (the acceptance suite
 * {@code agent_visible_area.robot} checks that, as it needs a display). While the menu is closed they
 * stay grafted below it, so they remain findable — without bounds, as they are not on screen.
 * Grafting them with bounds taken from the menu's origin pointed pointer input at the menu bar.
 * Accessible children that are not components — the entries of a list, for one — exist only in the
 * accessible view and are grafted as before.
 *
 * <p>No display is needed: nothing here is shown, so every menu is closed.
 */
class SwingMenuChildrenTest {

    @Test
    void a_closed_menu_lists_its_entries_without_a_place_on_screen() {
        JMenu menu = new JMenu("menu-help");
        menu.add(new JMenuItem("menu-help-about"));

        List<Object> entries = SwingTree.childrenOf(menu);
        assertEquals(1, entries.size(), "a closed menu's entry stays findable below the menu");
        assertEquals(1, SwingTree.childCountOf(menu), "the count must agree without building the children");
        assertNull(SwingTree.boundsOf(entries.get(0)), "an entry that is not shown has no place on screen");
    }

    @Test
    void accessible_children_that_are_not_components_are_still_listed() {
        JList<String> list = new JList<String>(new String[] {"Alpha", "Beta", "Gamma"});

        assertEquals(3, SwingTree.childrenOf(list).size(), "the entries of a list exist only in the accessible view");
        assertEquals(3, SwingTree.childCountOf(list));
    }
}
