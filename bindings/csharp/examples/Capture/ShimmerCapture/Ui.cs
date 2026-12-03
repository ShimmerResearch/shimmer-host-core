// Small helpers for building the windows in code: a label, a button, a row, a choice, a section, a
// message box, and saving or picking files.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input.Platform;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Platform.Storage;

namespace ShimmerCapture
{
    internal static class Ui
    {
        public static readonly IBrush Muted = new SolidColorBrush(Color.FromRgb(0x80, 0x80, 0x80));
        public static readonly IBrush Good = new SolidColorBrush(Color.FromRgb(0x2E, 0x9E, 0x4F));
        public static readonly IBrush Warn = new SolidColorBrush(Color.FromRgb(0xD9, 0x8A, 0x1C));
        public static readonly IBrush Bad = new SolidColorBrush(Color.FromRgb(0xD6, 0x3B, 0x3B));
        public static readonly FontFamily Mono = new FontFamily("Menlo, Consolas, DejaVu Sans Mono, monospace");

        public static TextBlock Label(string text = "", double size = 13, bool bold = false, IBrush? brush = null, bool wrap = false)
        {
            var t = new TextBlock
            {
                Text = text,
                FontSize = size,
                FontWeight = bold ? FontWeight.SemiBold : FontWeight.Normal,
                TextWrapping = wrap ? TextWrapping.Wrap : TextWrapping.NoWrap,
                TextTrimming = wrap ? TextTrimming.None : TextTrimming.CharacterEllipsis,
                VerticalAlignment = VerticalAlignment.Center,
            };
            // A colour only where one is given: null would blank the theme's own.
            if (brush != null) t.Foreground = brush;
            return t;
        }

        /// <summary>Colours a text, or gives it the theme's colour back for null.</summary>
        public static void Tint(TextBlock t, IBrush? brush)
        {
            if (brush != null) t.Foreground = brush;
            else t.ClearValue(TextBlock.ForegroundProperty);
        }

        public static Button Button(string text, Action onClick)
        {
            var b = new Button { Content = text, Padding = new Thickness(10, 4), VerticalAlignment = VerticalAlignment.Center };
            b.Click += (_, _) => onClick();
            return b;
        }

        public static StackPanel Row(params Control[] children)
        {
            var p = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            p.Children.AddRange(children);
            return p;
        }

        public static WrapPanel Wrap(params Control[] children)
        {
            var p = new WrapPanel { Orientation = Orientation.Horizontal };
            foreach (var c in children)
            {
                c.Margin = new Thickness(0, 0, 8, 6);
                p.Children.Add(c);
            }
            return p;
        }

        public static StackPanel Column(double spacing, params Control[] children)
        {
            var p = new StackPanel { Orientation = Orientation.Vertical, Spacing = spacing };
            p.Children.AddRange(children);
            return p;
        }

        public static ComboBox Choice<T>(IEnumerable<T> items, Func<T, string> text, int selected = 0)
        {
            var list = items.ToList();
            var c = new ComboBox { ItemsSource = list.Select(text).ToList(), SelectedIndex = Math.Min(selected, list.Count - 1), MinWidth = 90, VerticalAlignment = VerticalAlignment.Center };
            c.Tag = list;
            return c;
        }

        public static T Chosen<T>(ComboBox c) => ((List<T>)c.Tag!)[Math.Max(0, c.SelectedIndex)];

        /// <summary>A titled group of controls, as a card.</summary>
        public static Border Section(string title, params Control[] children)
        {
            var p = Column(6, new Control[] { Label(title, 12, true, Muted) }.Concat(children).ToArray());
            return new Border
            {
                Child = p,
                Padding = new Thickness(10),
                CornerRadius = new CornerRadius(6),
                BorderThickness = new Thickness(1),
                BorderBrush = new SolidColorBrush(Color.FromArgb(0x40, 0x80, 0x80, 0x80)),
            };
        }

        /// <summary>A message, with OK; or a question, true for its first answer.</summary>
        public static async Task<bool> Ask(Window owner, string title, string text, string yes = "OK", string? no = null)
        {
            var result = false;
            var w = new Window { Title = title, Width = 460, SizeToContent = SizeToContent.Height, WindowStartupLocation = WindowStartupLocation.CenterOwner, CanResize = false };
            var buttons = Row();
            buttons.HorizontalAlignment = HorizontalAlignment.Right;
            if (no != null) buttons.Children.Add(Button(no, () => w.Close()));
            buttons.Children.Add(Button(yes, () => { result = true; w.Close(); }));
            w.Content = new StackPanel { Margin = new Thickness(16), Spacing = 14, Children = { Label(text, 13, wrap: true), buttons } };
            await w.ShowDialog(owner);
            return result;
        }

        /// <summary>Asks where to save a file, and writes it; its path, or null if not saved.</summary>
        public static async Task<string?> Save(Window owner, string suggested, string text)
        {
            var file = await owner.StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions { SuggestedFileName = suggested, ShowOverwritePrompt = true });
            var path = file?.TryGetLocalPath();
            if (path == null) return null;
            await File.WriteAllTextAsync(path, text);
            return path;
        }

        /// <summary>Asks where to save a file; its path, or null. The caller writes it.</summary>
        public static async Task<string?> SavePath(Window owner, string suggested)
        {
            var file = await owner.StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions { SuggestedFileName = suggested, ShowOverwritePrompt = true });
            return file?.TryGetLocalPath();
        }

        /// <summary>Asks for a folder; its path, or null.</summary>
        public static async Task<string?> PickFolder(Window owner, string title)
        {
            var folders = await owner.StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions { Title = title, AllowMultiple = false });
            return folders.Count == 0 ? null : folders[0].TryGetLocalPath();
        }

        /// <summary>Asks for a file to open; its path, or null.</summary>
        public static async Task<string?> PickFile(Window owner, string title)
        {
            var files = await owner.StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions { Title = title, AllowMultiple = false });
            return files.Count == 0 ? null : files[0].TryGetLocalPath();
        }

        public static async Task Copy(Window owner, string text)
        {
            if (owner.Clipboard != null) await owner.Clipboard.SetTextAsync(text);
        }
    }
}
