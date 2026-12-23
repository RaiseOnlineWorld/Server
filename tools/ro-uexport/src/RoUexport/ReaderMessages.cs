using Newtonsoft.Json.Linq;
using Serilog;
using Serilog.Core;
using Serilog.Events;

namespace RoUexport;

/// <summary>
/// The warnings and errors CUE4Parse writes to its log while it reads packages. It returns a half read object as if it
/// were whole, so without this a broken decode leaves no trace. Kept per message form with a count and the first texts;
/// they go into the report.
/// </summary>
internal sealed class ReaderMessages : ILogEventSink
{
    private const int KeptTexts = 5;
    private static readonly ReaderMessages Sink = new();
    private readonly SortedDictionary<string, (long Count, SortedSet<string> Texts)> _seen = new(StringComparer.Ordinal);

    /// <summary>Starts to listen; what an earlier run in this process collected is dropped.</summary>
    public static void Listen()
    {
        lock (Sink._seen)
        {
            Sink._seen.Clear();
        }

        Serilog.Log.Logger = new LoggerConfiguration().MinimumLevel.Warning().WriteTo.Sink(Sink).CreateLogger();
    }

    public static JObject ToJson()
    {
        lock (Sink._seen)
        {
            var json = new JObject();
            foreach (var (form, (count, texts)) in Sink._seen)
            {
                json[form] = new JObject { ["count"] = count, ["examples"] = new JArray(texts) };
            }

            return json;
        }
    }

    public void Emit(LogEvent logEvent)
    {
        var form = $"{logEvent.Level}: {logEvent.MessageTemplate.Text}";
        var text = logEvent.RenderMessage(System.Globalization.CultureInfo.InvariantCulture);
        lock (_seen)
        {
            var (count, texts) = _seen.TryGetValue(form, out var old) ? old : (0, new SortedSet<string>(StringComparer.Ordinal));
            texts.Add(text);
            if (texts.Count > KeptTexts)
            {
                texts.Remove(texts.Max!);
            }

            _seen[form] = (count + 1, texts);
        }
    }
}
