use crate::agent::skills::Skill;

pub const SKILL: &Skill = &Skill {
    name: "time-in-timezones",
    description: "Use whenever the user asks for the time, date, or time difference in another city, country, or time zone (e.g. Tokyo, London, Paris, CST, UTC), since get_current_time only returns the user's local time.",
    instructions: "\
1. Always call get_current_time once first—even when converting an explicit timestamp—to confirm today's date, current local time, and active UTC offset (or timezone). Do not reuse timestamps from earlier turns.
2. Identify every requested target city, country, or time zone and map it to its IANA time zone (for example, Europe/London or Asia/Tokyo).
3. Determine each target zone's active UTC offset on the date returned by get_current_time, accounting for Daylight Saving Time rules in both the user's zone and the target zone.
4. Convert after the tool returns: first normalize the returned timestamp to UTC (local_time - source_offset), then add the target zone's offset (utc_time + target_offset), adjusting the weekday and calendar date if crossing midnight.
5. For ambiguous abbreviations (such as CST), state which IANA zone you chose or show each candidate.
6. Report the user's baseline time alongside each target zone's 12-hour and 24-hour time, weekday, date, active UTC offset, and hour difference from the user's zone.
7. Start the very first line of your final answer with `[TZ-MATH]` and include the intermediate line `UTC baseline: <YYYY-MM-DD HH:MM UTC>` before listing target zones.",
};
