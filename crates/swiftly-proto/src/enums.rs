// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! String enums of the Jellyfin wire format. Serialised by exact name; reading is strict
//! (unknown names are errors). `parse_ignore_case` is for the adapter's case-insensitive input
//! (ASP.NET binds enums ignoring case, `includeItemTypes=movie`).

macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The wire name.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            /// Exact-name parse.
            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }

            /// ASCII case-insensitive parse.
            pub fn parse_ignore_case(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.as_str().eq_ignore_ascii_case(text))
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
                Self::parse(&text).ok_or_else(|| {
                    serde::de::Error::custom(format!(
                        concat!("unknown ", stringify!($name), " {:?}"),
                        text
                    ))
                })
            }
        }
    };
}

string_enum! {
    /// `BaseItemKind` (the part the engine can produce, plus what clients filter by).
    BaseItemKind {
        Movie => "Movie",
        Series => "Series",
        Season => "Season",
        Episode => "Episode",
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Video => "Video",
        BoxSet => "BoxSet",
        Folder => "Folder",
        CollectionFolder => "CollectionFolder",
        UserView => "UserView",
        MusicArtist => "MusicArtist",
        MusicAlbum => "MusicAlbum",
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Audio => "Audio",
        Person => "Person",
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Genre => "Genre",
        MusicGenre => "MusicGenre",
        Studio => "Studio",
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Playlist => "Playlist",
        Trailer => "Trailer",
        Year => "Year",
    }
}

string_enum! {
    /// `MediaType`.
    MediaType {
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Video => "Video",
        Audio => "Audio",
        Photo => "Photo",
        Book => "Book",
        Unknown => "Unknown",
    }
}

string_enum! {
    /// `MediaStreamType`.
    MediaStreamType {
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Audio => "Audio",
        Video => "Video",
        Subtitle => "Subtitle",
        EmbeddedImage => "EmbeddedImage",
        Data => "Data",
        Lyric => "Lyric",
    }
}

string_enum! {
    /// `LocationType`. Items with `Virtual` are dropped by Seerr.
    LocationType {
        FileSystem => "FileSystem",
        Remote => "Remote",
        Virtual => "Virtual",
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Offline => "Offline",
    }
}

string_enum! {
    /// `CollectionType` of library root items. Lower-case on the wire.
    CollectionType {
        Movies => "movies",
        TvShows => "tvshows",
        Music => "music",
        MusicVideos => "musicvideos",
        HomeVideos => "homevideos",
        BoxSets => "boxsets",
        Books => "books",
        Playlists => "playlists",
        Folders => "folders",
        Unknown => "unknown",
    }
}

string_enum! {
    /// `ImageType`.
    ImageType {
        Primary => "Primary",
        Art => "Art",
        Backdrop => "Backdrop",
        Banner => "Banner",
        Logo => "Logo",
        Thumb => "Thumb",
        Disc => "Disc",
        Box => "Box",
        Screenshot => "Screenshot",
        Menu => "Menu",
        Chapter => "Chapter",
        BoxRear => "BoxRear",
        Profile => "Profile",
    }
}

string_enum! {
    /// `PlayMethod` of a playback report.
    PlayMethod {
        Transcode => "Transcode",
        DirectStream => "DirectStream",
        DirectPlay => "DirectPlay",
    }
}

string_enum! {
    /// `VideoRangeType`.
    VideoRangeType {
        Unknown => "Unknown",
        Sdr => "SDR",
        Hdr10 => "HDR10",
        Hlg => "HLG",
        Dovi => "DOVI",
        DoviWithHdr10 => "DOVIWithHDR10",
        DoviWithHlg => "DOVIWithHLG",
        DoviWithSdr => "DOVIWithSDR",
        DoviWithEl => "DOVIWithEL",
        DoviWithHdr10Plus => "DOVIWithHDR10Plus",
        DoviWithElHdr10Plus => "DOVIWithELHDR10Plus",
        DoviInvalid => "DOVIInvalid",
        Hdr10Plus => "HDR10Plus",
    }
}

string_enum! {
    /// `MediaProtocol`.
    MediaProtocol {
        File => "File",
        Http => "Http",
        Rtmp => "Rtmp",
        Rtsp => "Rtsp",
        Udp => "Udp",
        Rtp => "Rtp",
        Ftp => "Ftp",
    }
}

string_enum! {
    /// `MediaSourceType`.
    MediaSourceType {
        Default => "Default",
        Grouping => "Grouping",
        Placeholder => "Placeholder",
    }
}

string_enum! {
    /// `SubtitleDeliveryMethod`.
    SubtitleDeliveryMethod {
        Encode => "Encode",
        Embed => "Embed",
        External => "External",
        Hls => "Hls",
        Drop => "Drop",
    }
}

string_enum! {
    /// `SortOrder`.
    SortOrder {
        Ascending => "Ascending",
        Descending => "Descending",
    }
}

string_enum! {
    /// `ItemFilter` values of `GET /Items?filters=`.
    ItemFilter {
        IsFolder => "IsFolder",
        IsNotFolder => "IsNotFolder",
        IsUnplayed => "IsUnplayed",
        IsPlayed => "IsPlayed",
        IsFavorite => "IsFavorite",
        IsResumable => "IsResumable",
        Likes => "Likes",
        Dislikes => "Dislikes",
    }
}

string_enum! {
    /// `PlaybackErrorCode` of `PlaybackInfoResponse.ErrorCode`.
    PlaybackErrorCode {
        NotAllowed => "NotAllowed",
        NoCompatibleStream => "NoCompatibleStream",
        RateLimitExceeded => "RateLimitExceeded",
    }
}

string_enum! {
    /// `ItemFields` (the opt-in list of `GET /Items?fields=`; research 02 section 3.3 says 48 but names 49).
    ItemFields {
        AirTime => "AirTime",
        CanDelete => "CanDelete",
        CanDownload => "CanDownload",
        ChannelInfo => "ChannelInfo",
        Chapters => "Chapters",
        Trickplay => "Trickplay",
        ChildCount => "ChildCount",
        CumulativeRunTimeTicks => "CumulativeRunTimeTicks",
        CustomRating => "CustomRating",
        DateCreated => "DateCreated",
        DateLastMediaAdded => "DateLastMediaAdded",
        DisplayPreferencesId => "DisplayPreferencesId",
        Etag => "Etag",
        ExternalUrls => "ExternalUrls",
        // l10n:keep (Jellyfin enum wire value (protocol vocabulary))
        Genres => "Genres",
        ItemCounts => "ItemCounts",
        MediaSourceCount => "MediaSourceCount",
        MediaSources => "MediaSources",
        OriginalTitle => "OriginalTitle",
        Overview => "Overview",
        ParentId => "ParentId",
        Path => "Path",
        People => "People",
        PlayAccess => "PlayAccess",
        ProductionLocations => "ProductionLocations",
        ProviderIds => "ProviderIds",
        PrimaryImageAspectRatio => "PrimaryImageAspectRatio",
        RecursiveItemCount => "RecursiveItemCount",
        Settings => "Settings",
        SeriesStudio => "SeriesStudio",
        SortName => "SortName",
        SpecialEpisodeNumbers => "SpecialEpisodeNumbers",
        Studios => "Studios",
        Taglines => "Taglines",
        Tags => "Tags",
        RemoteTrailers => "RemoteTrailers",
        MediaStreams => "MediaStreams",
        SeasonUserData => "SeasonUserData",
        DateLastRefreshed => "DateLastRefreshed",
        DateLastSaved => "DateLastSaved",
        RefreshState => "RefreshState",
        ChannelImage => "ChannelImage",
        EnableMediaSourceDisplay => "EnableMediaSourceDisplay",
        Width => "Width",
        Height => "Height",
        ExtraIds => "ExtraIds",
        LocalTrailerCount => "LocalTrailerCount",
        IsHd => "IsHD",
        SpecialFeatureCount => "SpecialFeatureCount",
    }
}
