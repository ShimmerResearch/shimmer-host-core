/// Which of an IF820's two update services a link found: the plain one, or the one for signed
/// images. What a recorded sensor's update channel opens (`RecordedUpdateChannel`), and
/// `If820Update.Service` in ShimmerIf820, which takes it.
public enum If820Service: Equatable, Sendable {
    case plain, secure
}
