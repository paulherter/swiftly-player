import SwiftUI
import SwiftlyMusicCore

/// **"Wer hört?"**: the public users of a Jellyfin server as round marks (picture or initial) with the name below,
/// like the Player's "Wer schaut?" (`LoginView.choice`). One tap chooses (white ring, two points), a second lets go.
/// The core words the title and keeps who is chosen; this file only lays it out.
struct PeoplePicker: View {
    let title: String
    let people: [PersonRow]
    let disabled: Bool
    let choose: (String) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {   // token-lint: allow title to the marks, no token yet
            Text(verbatim: title)
                .growing(Theme.captionDefaultStep)
                .foregroundStyle(Theme.fontQuiet)
            ScrollView(.horizontal) {
                HStack(spacing: 16) {   // token-lint: allow gap between marks, as the Player's choice row
                    ForEach(people, id: \.id) { person in
                        Button {
                            Theme.jerk(.lightweight)
                            choose(person.id)
                        } label: {
                            PersonMark(person: person)
                        }
                        .buttonStyle(Theme.PressRow())
                        .accessibilityAddTraits(person.chosen ? .isSelected : [])
                    }
                }
                .padding(.vertical, 2)   // token-lint: allow room for the ring, as the Player's choice row
            }
            .scrollIndicators(.hidden)
            // The marks reach the screen edge: the row scrolls under the page margin instead of stopping at it.
            .padding(.horizontal, -Theme.edgeSpacing)
            .contentMargins(.horizontal, Theme.edgeSpacing, for: .scrollContent)
        }
        .disabled(disabled)
    }
}

/// One person: the profile picture (or the initial on the accent-free green of the Player's `ProfileCharacter`), the name.
private struct PersonMark: View {
    let person: PersonRow

    private static let size: CGFloat = 60   // token-lint: allow the Player's account mark

    var body: some View {
        VStack(spacing: 8) {   // token-lint: allow mark to name, as the Player's account mark
            Picture(url: person.imageUrl.flatMap(URL.init(string:)), width: Self.size, height: Self.size, corner: Self.size / 2) {
                Text(verbatim: String(person.name.prefix(1)).uppercased())
                    .font(Theme.rail)
                    .foregroundStyle(Theme.font)
                    .frame(width: Self.size, height: Self.size)
                    .background(LinearGradient(colors: [Color(red: 0, green: 0.478, blue: 0.498), Color(red: 0, green: 0.290, blue: 0.306)],   // token-lint: allow kit ProfileCharacter #007A7F #004A4E
                                               startPoint: .topLeading, endPoint: .bottomTrailing))
            }
            .clipShape(Circle())
            .overlay { if person.chosen { Circle().strokeBorder(Theme.font, lineWidth: 2) } }
            .animation(Theme.toggle, value: person.chosen)
            Text(verbatim: person.name)
                .growing(13, .medium)   // token-lint: allow the Player's account name
                .foregroundStyle(person.chosen ? Theme.font : Theme.fontQuiet)
                .lineLimit(2)
                .multilineTextAlignment(.center)
                .minimumScaleFactor(0.85)
        }
        .frame(width: 84)   // token-lint: allow the Player's account mark column
        .accessibilityElement(children: .combine)
    }
}
