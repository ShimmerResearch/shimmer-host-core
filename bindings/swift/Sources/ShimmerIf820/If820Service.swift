/// Which of an IF820's two update services a link found: the plain one, or the one for signed
/// images. What the recorded sensor's update channel opens (`RecordedUpdateChannel`), and what
/// `If820Update` takes, as `If820Update.Service`.
public enum If820Service: Equatable, Sendable {
    case plain, secure
}
