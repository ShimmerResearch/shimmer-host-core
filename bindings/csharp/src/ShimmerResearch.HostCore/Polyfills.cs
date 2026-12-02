// What C# 9's records and init accessors need on netstandard2.0, which predates them.
#if !NET5_0_OR_GREATER
namespace System.Runtime.CompilerServices
{
    internal static class IsExternalInit { }
}
#endif
