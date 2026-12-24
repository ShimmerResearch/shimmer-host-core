// C ABI 51: a Verisense session's queries, as a host uses them: their codes and names, the reply's
// bytes, the clock set, and what each refuses. Every query is replayed by TraceReplayTests.

using System;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.Verisense;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class Abi51Tests
    {
        /// <summary>A session through its bootstrap, READY, with the clock trace's unit.</summary>
        private static VerisenseSession Ready()
        {
            var s = new VerisenseSession();
            s.Connect(1000);
            var received = File.ReadLines(TraceReplayTests.TracePath("verisense_session_clock_read_and_set"))
                .Select(line => line.Split('\t')).Where(f => f[0] == "call" && f[1] == "receive").Take(2);
            foreach (var call in received) s.Receive(TraceReplayTests.FromHex(call[3]), long.Parse(call[2]));
            Assert.Equal(State.Ready, s.State);
            return s;
        }

        [Fact]
        public void TheQueriesCodesAndNamesAreTheLibrarys()
        {
            Assert.Equal(53u, Abi.Version);
            Assert.Equal(Abi.Version, Library.AbiVersion);
            var header = File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));
            int Defined(string name) => int.Parse(Regex.Match(header, $@"^#define {name} (\d+)", RegexOptions.Multiline).Groups[1].Value);
            Assert.Equal((int)VerisenseEventKind.QueryResult, Defined("SHIMMER_EVENT_VERISENSE_QUERY_RESULT"));
            var names = new[]
            {
                "status", "status2", "time", "set_time", "ble_link_parameters", "ble_link_optimisation",
                // from C ABI 53
                "pending_events", "event_log", "record_buffer_details", "rwc_schedule", "flash_lookup_table",
                "production_config", "operational_config",
            };
            var queries = Enum.GetValues<VerisenseQuery>();
            Assert.Equal(names, queries.Select(q => q.Name()));
            foreach (var q in queries) Assert.Equal((int)q, Defined("SHIMMER_VERISENSE_QUERY_" + q.Name().ToUpperInvariant()));
        }

        [Fact]
        public void AQuerysReplyIsGiven()
        {
            using var s = Ready();
            Assert.Equal(TraceReplayTests.FromHex("150000"), Assert.Single(s.Query(VerisenseQuery.Time, 1040).Writes).Data);
            var e = Assert.Single(s.Receive(TraceReplayTests.FromHex("350700f888c801ae0700"), 1060).Events);
            Assert.Equal(VerisenseEventKind.QueryResult, e.Kind);
            Assert.Equal(VerisenseQuery.Time, e.Query);
            Assert.True(e.Complete && e.Answered);
            Assert.Equal(TraceReplayTests.FromHex("f888c801ae0700"), e.Data);
            Assert.Equal("the clock read: 29919480 minutes and 1966 ticks since 1970", e.Text);
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public void TheClockIsSetAndATimeBefore1970IsNotSent()
        {
            using var s = Ready();
            Assert.Equal(TraceReplayTests.FromHex("2507003489c801000000"), Assert.Single(s.SetTime(1795172400000, 1040).Writes).Data);
            var e = Assert.Single(s.Receive(TraceReplayTests.FromHex("450000"), 1060).Events);
            Assert.Equal((VerisenseQuery.SetTime, true, false, "the clock set"), (e.Query, e.Complete, e.Answered, e.Text));
            var output = s.SetTime(-1, 1080);
            Assert.Empty(output.Writes);
            Assert.Equal((VerisenseQuery.SetTime, false, false), (output.Events[0].Query, output.Events[0].Complete, output.Events[0].Answered));
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public void WhatAQueryRefusesLeavesTheSessionAsItWas()
        {
            using var s = new VerisenseSession();
            Assert.Throws<ArgumentException>(() => s.Query(VerisenseQuery.SetTime, 0));
            Assert.Throws<ShimmerLibraryException>(() => s.Query((VerisenseQuery)13, 0));
            Assert.Throws<ShimmerLibraryException>(() => s.Query((VerisenseQuery)(-1), 0));
            Assert.Equal(State.Disconnected, s.State);
            // Before the bootstrap a query is out of place: the session fails, as for any call.
            Assert.Equal(VerisenseCause.Refused, s.Query(VerisenseQuery.Status2, 0).Events[0].Cause);
            Assert.Equal(State.Failed, s.State);
        }
    }
}
