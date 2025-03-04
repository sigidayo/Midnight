pub enum SubscriptionMode {
    Subscribe,
    Unsubscribe,
}

#[derive(Debug, poise::ChoiceParameter)]
pub enum ChannelType {
    Mapfeed,
    Music,
    Groups,
    TopPlays,
}
