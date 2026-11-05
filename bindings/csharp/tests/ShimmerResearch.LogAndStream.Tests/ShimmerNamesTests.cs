// The rule a scan and a BLE link apply (bindings/HOST.md, finding a Shimmer over BLE), held to what
// units advertise: a Shimmer3R the same name both ways, with its serial service; a Shimmer3 its stock
// BLE name, S3BLE-XXXX, while its device name is its Classic one.
using System;
using ShimmerResearch.LogAndStream.Ble;
using Xunit;

namespace ShimmerResearch.LogAndStream.Tests
{
    public class ShimmerNamesTests
    {
        private static readonly Guid Cyspp = Guid.Parse("65333333-A115-11E2-9E9A-0800200CA100");

        [Fact]
        public void AShimmer3RIsAShimmerByItsNameOrItsService()
        {
            Assert.True(ShimmerNames.IsShimmer("Shimmer3R-86F8-BLE", null, new[] { Cyspp }));
            Assert.True(ShimmerNames.IsShimmer("Shimmer3R-86F8-BLE", null));
            // Renamed through the names view: still found by its service.
            Assert.True(ShimmerNames.IsShimmer("AcmeBLE-86F8-BLE", null, new[] { Cyspp }));
        }

        [Fact]
        public void AShimmer3AdvertisingItsStockBleNameIsAShimmer()
        {
            // What a Shimmer3 (RN4678) advertises: its stock BLE name, and no service.
            Assert.True(ShimmerNames.IsShimmer("S3BLE-BE69", null));
            Assert.True(ShimmerNames.IsShimmer("S3BLE-BE69", "Shimmer3-BE69"));
            Assert.True(ShimmerNames.IsShimmer(null, "Shimmer3-BE69"));
        }

        [Fact]
        public void OtherDevicesAreNot()
        {
            Assert.False(ShimmerNames.IsShimmer("Polar H10 1234", null));
            Assert.False(ShimmerNames.IsShimmer(null, null, Array.Empty<Guid>()));
            Assert.False(ShimmerNames.IsShimmer("AcmeBLE-BE69", "Acme-BE69"));
        }

        [Fact]
        public void ALinkMatchesEitherName()
        {
            Assert.True(ShimmerNames.Matches("Shimmer3-BE69", "S3BLE-BE69", "Shimmer3-BE69"));
            Assert.True(ShimmerNames.Matches("S3BLE-BE69", "S3BLE-BE69", null));
            Assert.False(ShimmerNames.Matches("Shimmer3-BE69", "S3BLE-BE69", null));
            Assert.False(ShimmerNames.Matches("Shimmer3R-2F31", "Shimmer3R-86F8-BLE", "Shimmer3R-86F8-BLE"));
        }

        [Fact]
        public void AScanListsTheDeviceNameFirst()
        {
            Assert.Equal("Shimmer3-BE69", ShimmerNames.Shown("S3BLE-BE69", "Shimmer3-BE69"));
            Assert.Equal("S3BLE-BE69", ShimmerNames.Shown("S3BLE-BE69", null));
            Assert.Equal("S3BLE-BE69", ShimmerNames.Shown("S3BLE-BE69", ""));
            Assert.Null(ShimmerNames.Shown(null, null));
        }
    }
}
