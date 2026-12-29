using Newtonsoft.Json.Linq;
using RoUexport;
using RoUexport.Locres;
using Xunit;

namespace RoUexport.FullTests;

/// <summary>
/// P9-459: the game text of a client of the served build 2026-12-23 (RO_CLIENT_PAKS_DIR_2026_12_23, else
/// RO_CLIENT_PAKS_DIR when its program is of that build, <see cref="ClientPaths"/>; the pak key and the usmap as for
/// every command). Fails without them (no soft skip).
/// </summary>
public sealed class LocresFullTests
{
    private const string Build = "2026-12-23";

    private static readonly string Repo = Cli.FindRepoRoot();

    [Fact]
    public void The_game_text_holds_the_lines_of_the_macro_captcha_and_two_runs_agree()
    {
        var outDir = Path.Combine(Repo, "tmp", "locres-full-test", Guid.NewGuid().ToString("N"));
        try
        {
            var config = ExportConfig.LoadForBuild(Environment.GetEnvironmentVariable, Repo, Build);
            Secrets.Key = config.AesKey;
            using var pp = PinnedProvider.Open(config, EnumNames.Load(Path.Combine(Repo, "tools", "ro-uexport", "enum-names.json")), _ => { });
            var first = Path.Combine(outDir, "1");
            var second = Path.Combine(outDir, "2");
            var (files, strings) = LocresExporter.Run(pp, first, "GamePlayLocalization", _ => { });
            LocresExporter.Run(pp, second, "GamePlayLocalization", _ => { });
            // The RE read 7130 strings in each of en and tr (docs/phase-9/re-k363-macro-captcha-anticheat-spymod-userinfo-spectator.md).
            Assert.True(files >= 2, $"vacuum guard: {files} files");
            Assert.True(strings >= 2 * 7_000, $"vacuum guard: {strings} strings");
            var text = File.ReadAllText(Path.Combine(first, LocresExporter.OutputFile));
            Assert.Contains("Macro Protection Captcha", text, StringComparison.Ordinal);
            Assert.Contains("Macro has been detected. Item upgrade disabled.", text, StringComparison.Ordinal);
            Assert.NotNull(JToken.Parse(text));
            Assert.Equal(text, File.ReadAllText(Path.Combine(second, LocresExporter.OutputFile)));
        }
        finally
        {
            if (Directory.Exists(outDir))
            {
                Directory.Delete(outDir, recursive: true);
            }
        }
    }
}
