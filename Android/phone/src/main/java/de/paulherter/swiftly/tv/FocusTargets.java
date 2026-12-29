package de.paulherter.swiftly.tv;

import androidx.compose.ui.focus.FocusRequester;

/**
 * Whether a requester stands on the page. Compose has no public question for it: `requestFocus()` answers `false` both for a target that
 * is missing and for one that is locked. Java, because Kotlin does not let this module see the list; a Compose that renames it stops the build.
 */
final class FocusTargets {
    private FocusTargets() {}

    static boolean present(FocusRequester requester) {
        return requester.getFocusRequesterNodes$androidx_compose_ui_ui().getSize() != 0;
    }
}
