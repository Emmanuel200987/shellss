pub enum Mood {
    Idle,
    Playing,
    Searching,
    Downloading,
    Offline,
}

pub fn frame(mood: Mood, tick: usize) -> &'static str {
    match mood {
        Mood::Idle => [" /\\_/\\\n( -.- ) zZ", " /\\_/\\\n( u.u ) zZ"][(tick / 8) % 2],
        Mood::Playing => [" /\\_/\\\n( o.o ) ♪", " /\\_/\\\n( ^.^ ) ♫"][(tick / 3) % 2],
        Mood::Searching => [" /\\_/\\\n( o.o ) ?", " /\\_/\\\n( o.O ) ?"][(tick / 4) % 2],
        Mood::Downloading => [" /\\_/\\\n( >.< ) ↓", " /\\_/\\\n( ^.^ ) ↓"][(tick / 3) % 2],
        Mood::Offline => [" /\\_/\\\n( -.- ) off", " /\\_/\\\n( u.u ) off"][(tick / 8) % 2],
    }
}
