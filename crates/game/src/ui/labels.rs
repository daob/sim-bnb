//! Player-facing words for simulation enums and data keys. The simulation speaks in enums
//! and keys (CONTRIBUTING "Style"); every panel turns them into words here, so the UI never
//! shows a `Debug` name such as `PlatformA` or `EnSuite`.

use sim_core::Account;
use sim_core::domain::calendar::Season;
use sim_core::domain::events::Deck;
use sim_core::domain::guests::{Archetype, Attraction, CancellationPolicy, Channel, MessageTopic};
use sim_core::domain::house::{FurnishItem, HouseSystem, RoomRole, Tier, Upgrade};
use sim_core::domain::household::{FamilyTime, MemberRole, MemberTrait, Need, Skill};
use sim_core::domain::ops::{HelpKind, TaskKind};
use sim_core::domain::rules::Rule;
use sim_core::domain::stay::{FactTag, ReputationTier, ReviewReplyTone, StayFactor};

/// A data key as a capitalised phrase: `"noise_complaint"` → `"Noise complaint"`.
pub fn key(k: &str) -> String {
    narrator::templates::cap(&narrator::templates::humanise(k))
}

/// An enum value with no word table yet (chapters, goals, endings) as words:
/// `FirstSummer` → `"First summer"`.
pub fn words(v: &impl std::fmt::Debug) -> String {
    let raw = format!("{v:?}");
    let mut out = String::new();
    for (i, ch) in raw.chars().take_while(|c| c.is_alphanumeric()).enumerate() {
        if ch.is_uppercase() && i > 0 {
            out.push(' ');
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// Fail state.
pub fn fail(f: sim_core::domain::progress::FailState) -> &'static str {
    use sim_core::domain::progress::FailState::*;
    match f {
        Bankruptcy => "bankruptcy",
        PermitWithdrawn => "permit withdrawn",
        FamilyClosed => "the family closes the B&B",
        DoctorsOrders => "doctor's orders",
    }
}

/// Booking channel.
pub fn channel(c: Channel) -> &'static str {
    match c {
        Channel::PlatformA => "Platform A",
        Channel::PlatformB => "Platform B",
        Channel::OwnWebsite => "Own website",
        Channel::HostNetwork => "Host network",
    }
}

/// Room role.
pub fn room_role(r: RoomRole) -> &'static str {
    match r {
        RoomRole::Guest => "Guest room",
        RoomRole::Shared => "Shared",
        RoomRole::Family => "Family",
        RoomRole::Storage => "Storage",
    }
}

/// Furnishing item.
pub fn furnish_item(i: FurnishItem) -> &'static str {
    match i {
        FurnishItem::Bed => "bed",
        FurnishItem::Linen => "linen",
        FurnishItem::Decor => "decor",
        FurnishItem::BreakfastSetup => "breakfast set-up",
    }
}

/// Quality tier.
pub fn tier(t: Tier) -> &'static str {
    match t {
        Tier::Basic => "Basic",
        Tier::Good => "Good",
        Tier::Premium => "Premium",
    }
}

/// Upgrade.
pub fn upgrade(u: Upgrade) -> &'static str {
    match u {
        Upgrade::EnSuite => "En-suite bathroom",
        Upgrade::Soundproofing => "Soundproofing",
        Upgrade::SmartLock => "Smart lock",
        Upgrade::AirConditioning => "Air conditioning",
        Upgrade::GuestBike => "Guest bike",
        Upgrade::BikeShed => "Bike shed",
        Upgrade::WasherDryer => "Washer-dryer",
        Upgrade::MeshWifi => "Mesh Wi-Fi",
        Upgrade::FamilyDoorbell => "Family doorbell",
        Upgrade::GardenTerrace => "Garden terrace",
        Upgrade::Desk => "Desk",
        Upgrade::FireSafetyKit => "Fire safety kit",
        Upgrade::FamilyLounge => "Family lounge",
        Upgrade::TeenRoomMakeover => "Teen room makeover",
    }
}

/// House system.
pub fn system(s: HouseSystem) -> &'static str {
    match s {
        HouseSystem::Boiler => "Boiler",
        HouseSystem::Wifi => "Wi-Fi",
        HouseSystem::Plumbing => "Plumbing",
        HouseSystem::Heating => "Heating",
        HouseSystem::Insulation => "Insulation",
        HouseSystem::SmokeDetectors => "Smoke detectors",
    }
}

/// Cancellation policy.
pub fn policy(p: CancellationPolicy) -> &'static str {
    match p {
        CancellationPolicy::Flexible => "Flexible",
        CancellationPolicy::Moderate => "Moderate",
        CancellationPolicy::Strict => "Strict",
    }
}

/// Guest archetype.
pub fn archetype(a: Archetype) -> &'static str {
    match a {
        Archetype::CitySightseer => "city sightseer",
        Archetype::EventGoer => "event-goer",
        Archetype::Business => "business",
        Archetype::VisitingFamily => "visiting family",
        Archetype::SciencePark => "Science Park",
        Archetype::Romantic => "romantic",
        Archetype::Cyclist => "cyclist",
        Archetype::Budget => "budget",
        Archetype::LongStay => "long stay",
    }
}

/// Attraction on a guest's wishlist.
pub fn attraction(a: Attraction) -> &'static str {
    match a {
        Attraction::CentreCanals => "the centre and canals",
        Attraction::Rijksmuseum => "the Rijksmuseum",
        Attraction::VanGogh => "the Van Gogh Museum",
        Attraction::AnneFrank => "the Anne Frank House",
        Attraction::Keukenhof => "Keukenhof",
        Attraction::ZaanseSchans => "Zaanse Schans",
        Attraction::ConcertVenues => "a concert (ArenA, Ziggo Dome)",
        Attraction::DiemerparkMuiden => "Diemerpark and Muiden",
    }
}

/// What a guest's pre-arrival message is about.
pub fn message_topic(t: MessageTopic) -> &'static str {
    match t {
        MessageTopic::Parking => "parking",
        MessageTopic::LateArrival => "arriving late",
        MessageTopic::Diet => "diet or allergy",
        MessageTopic::Plans => "plans for the trip",
        MessageTopic::SmallTalk => "small talk",
    }
}

/// Ledger account.
pub fn account(a: Account) -> &'static str {
    match a {
        Account::RoomRevenue => "Room revenue",
        Account::Extras => "Extras",
        Account::TouristTaxCollected => "Tourist tax collected",
        Account::TouristTaxPaid => "Tourist tax paid",
        Account::PlatformFees => "Platform fees",
        Account::PaymentFees => "Payment fees",
        Account::Breakfast => "Breakfast",
        Account::Toiletries => "Toiletries",
        Account::Utilities => "Utilities",
        Account::Laundry => "Laundry",
        Account::Staff => "Staff",
        Account::Fixed => "Fixed costs",
        Account::Maintenance => "Maintenance",
        Account::Upgrades => "Upgrades",
        Account::Fees => "Fees",
        Account::Fines => "Fines",
        Account::Vat => "VAT",
        Account::IncomeTax => "Income tax",
        Account::PartnerIncome => "Partner income",
        Account::HostIncome => "Host income",
        Account::HouseholdCosts => "Household costs",
        Account::Interest => "Interest",
        Account::Loan => "Loan",
        Account::Refunds => "Refunds",
        Account::Other => "Other",
    }
}

/// Task kind.
pub fn task(k: TaskKind) -> String {
    match k {
        TaskKind::Breakfast => "Breakfast".into(),
        TaskKind::BreakfastChat => "Breakfast chat".into(),
        TaskKind::CheckIn => "Check-in".into(),
        TaskKind::Turnover => "Turnover".into(),
        TaskKind::Laundry => "Laundry".into(),
        TaskKind::MidStayRefresh => "Mid-stay refresh".into(),
        TaskKind::Shopping => "Shopping".into(),
        TaskKind::Messages => "Messages".into(),
        TaskKind::Maintenance(s) => format!("{} maintenance", system(s)),
        TaskKind::Paperwork => "Paperwork".into(),
        TaskKind::HygieneClean => "Kitchen hygiene clean".into(),
        TaskKind::LegionellaFlush => "Legionella flush".into(),
    }
}

/// Kind of paid help.
pub fn help(h: HelpKind) -> &'static str {
    match h {
        HelpKind::Cleaner => "Cleaner",
        HelpKind::Innsitter => "Innsitter",
    }
}

/// Kind of family time.
pub fn family_time(f: FamilyTime) -> &'static str {
    match f {
        FamilyTime::Dinner => "Family dinner",
        FamilyTime::Day => "Family day",
        FamilyTime::Trip => "Trip",
        FamilyTime::Hobby => "Hobby time",
    }
}

/// Host skill.
pub fn skill(s: Skill) -> &'static str {
    match s {
        Skill::Cooking => "Cooking",
        Skill::Cleaning => "Cleaning",
        Skill::Hospitality => "Hospitality",
        Skill::Admin => "Admin",
        Skill::Diy => "DIY",
    }
}

/// Family need.
pub fn need(n: Need) -> &'static str {
    match n {
        Need::Privacy => "Privacy",
        Need::Attention => "Attention",
        Need::Sleep => "Sleep",
        Need::Space => "Space",
        Need::Pride => "Pride",
    }
}

/// Household role.
pub fn member_role(r: MemberRole) -> &'static str {
    match r {
        MemberRole::Host => "you",
        MemberRole::Partner => "partner",
        MemberRole::Teen => "teen",
        MemberRole::Child => "child",
    }
}

/// Personality trait, with what it does.
pub fn member_trait(t: MemberTrait) -> (&'static str, &'static str) {
    match t {
        MemberTrait::Cook => ("Cook", "enjoys breakfast duty"),
        MemberTrait::Introvert => ("Introvert", "guest contact costs double"),
        MemberTrait::Handy => ("Handy", "cheap repairs"),
        MemberTrait::Worrier => ("Worrier", "stress spreads"),
        MemberTrait::Gamer => ("Gamer", "needs strong Wi-Fi"),
        MemberTrait::Entrepreneur => ("Entrepreneur", "wants a cut; great helper"),
        MemberTrait::Private => ("Private", "hates sharing the bathroom"),
        MemberTrait::EarlyRiser => ("Early riser", "noise before 7"),
        MemberTrait::Chatterbox => ("Chatterbox", "loves guests (some guests don't)"),
        MemberTrait::Shy => ("Shy", "shy with guests"),
    }
}

/// Event deck.
pub fn deck(d: Deck) -> &'static str {
    match d {
        Deck::Guests => "Guests",
        Deck::House => "House",
        Deck::Family => "Family",
        Deck::Community => "Neighbours",
        Deck::Market => "Market",
        Deck::Regulatory => "Municipality",
        Deck::Temptations => "Temptation",
    }
}

/// Rule broken at an inspection.
pub fn rule(r: Rule) -> &'static str {
    match r {
        Rule::NoPermit => "no permit",
        Rule::NoRegistration => "no registration number",
        Rule::TooManyGuests => "too many guests",
        Rule::AreaCap => "over the floor-area cap",
        Rule::NoResident => "no resident at home",
        Rule::Nachtregister => "guest register missing",
        Rule::FireSafety => "fire safety",
        Rule::FoodHygiene => "food hygiene",
        Rule::Legionella => "legionella",
        Rule::MusicLicence => "music licence",
        Rule::LodgingOnly => "lodging-only rule",
        Rule::WholeHomeRental => "whole-home rental",
        Rule::NightCap => "nights cap",
    }
}

/// Season.
pub fn season(s: Season) -> &'static str {
    match s {
        Season::Winter => "winter",
        Season::Spring => "spring",
        Season::Summer => "summer",
        Season::Autumn => "autumn",
    }
}

/// Review reply tone.
pub fn reply_tone(t: ReviewReplyTone) -> &'static str {
    match t {
        ReviewReplyTone::Calm => "calm",
        ReviewReplyTone::Defensive => "defensive",
    }
}

/// Reputation tier.
pub fn reputation(t: ReputationTier) -> &'static str {
    match t {
        ReputationTier::New => "New",
        ReputationTier::Trusted => "Trusted",
        ReputationTier::Favourite => "Favourite",
        ReputationTier::LocalInstitution => "Local institution",
    }
}

/// Stay factor.
pub fn factor(f: StayFactor) -> &'static str {
    match f {
        StayFactor::Cleanliness => "Cleanliness",
        StayFactor::Comfort => "Comfort",
        StayFactor::Breakfast => "Breakfast",
        StayFactor::Host => "Host",
        StayFactor::Quiet => "Quiet",
        StayFactor::Amenities => "Amenities",
        StayFactor::Location => "Location",
        StayFactor::Value => "Value",
    }
}

/// A short tag for a fact (review chips, card effects). The narrator has the long phrase.
pub fn fact(t: FactTag) -> &'static str {
    use FactTag::*;
    match t {
        Spotless => "spotless",
        Dusty => "dusty",
        ComfyBed => "comfy bed",
        TooHot => "too hot",
        TooCold => "too cold",
        GreatBreakfast => "great breakfast",
        EarlyBreakfast => "early breakfast",
        LateBreakfast => "late breakfast",
        DietMet => "diet met",
        DietMissed => "diet missed",
        FriendlyHost => "friendly host",
        FeltLikeFriend => "felt like a friend",
        SlowReplies => "slow replies",
        CheckInWait => "check-in wait",
        QuietNights => "quiet nights",
        ThinWalls => "thin walls",
        NoisyKids => "noisy kids",
        FastWifi => "fast Wi-Fi",
        WeakWifi => "weak Wi-Fi",
        ColdShower => "cold shower",
        Leak => "leak",
        SharedBathroom => "shared bathroom",
        Bikes => "bikes",
        EasyTransit => "easy transit",
        GreatTip => "great tip",
        KeukenhofTip => "Keukenhof tip",
        TicketTip => "ticket tip",
        MissedAttraction => "missed attraction",
        Cat => "the cat",
        CatAllergy => "cat allergy",
        LovelyKids => "lovely kids",
        GoodValue => "good value",
        Overpriced => "overpriced",
        Surprise => "surprise",
        HandledWell => "handled well",
        Terrace => "terrace",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_words_not_debug_names() {
        assert_eq!(channel(Channel::PlatformA), "Platform A");
        assert_eq!(upgrade(Upgrade::EnSuite), "En-suite bathroom");
        assert_eq!(
            task(TaskKind::Maintenance(HouseSystem::Wifi)),
            "Wi-Fi maintenance"
        );
        assert_eq!(key("noise_complaint"), "Noise complaint");
        assert_eq!(words(&Upgrade::FamilyDoorbell), "Family doorbell");
    }
}
