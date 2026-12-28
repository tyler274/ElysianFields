#![forbid(unsafe_code)]

use ef_hsr_story_campaign_complete::{
    CampaignCompleteError, CampaignProgressionState, build_campaign_catalog,
    check_volume_metadata_spoiler_safe,
};

#[test]
fn volume_metadata_firewall_blocks_volume_id_act_id_and_speaker_cast_leaks() {
    let catalog = build_campaign_catalog().expect("campaign catalog");
    let probe = concat!("ni", "hilux");

    let mut bad_vol_id = catalog.find_volume("book-02").expect("book-02").clone();
    bad_vol_id.volume_id = format!("book-02-{probe}");
    assert!(matches!(
        check_volume_metadata_spoiler_safe(&bad_vol_id, &[]),
        Err(CampaignCompleteError::SpoilerAliasLeak { field, .. }) if field == "volume_id"
    ));

    let mut bad_act_id = catalog.find_volume("book-03").expect("book-03").clone();
    bad_act_id.acts[0].act_id = format!("book-03-act-{probe}");
    assert!(matches!(
        check_volume_metadata_spoiler_safe(&bad_act_id, &[]),
        Err(CampaignCompleteError::SpoilerAliasLeak { field, .. }) if field.ends_with(":act_id")
    ));

    let mut bad_speaker = catalog.find_volume("book-04a").expect("book-04a").clone();
    bad_speaker.acts[0].speaker_cast.push(probe.to_owned());
    assert!(matches!(
        check_volume_metadata_spoiler_safe(&bad_speaker, &[]),
        Err(CampaignCompleteError::SpoilerAliasLeak { field, .. }) if field.ends_with(":speaker_cast")
    ));
}

#[test]
fn full_campaign_firewall_blocks_early_card_id_and_set_code_leaks() {
    let base_catalog = build_campaign_catalog().expect("campaign catalog");
    let state = CampaignProgressionState::new_book_one(&base_catalog).expect("init book 1");
    let probe = concat!("ni", "hilux");

    let mut bad_card_id_catalog = base_catalog.clone();
    let card = bad_card_id_catalog
        .cards
        .iter_mut()
        .find(|c| c.spoiler_book_gate <= 4)
        .expect("early card");
    card.card_id = format!("jvi-{probe}");
    assert!(matches!(
        state.audit_full_campaign_firewall(&bad_card_id_catalog, &[]),
        Err(CampaignCompleteError::SpoilerAliasLeak { field, .. }) if field == "card_id"
    ));

    let mut bad_set_code_catalog = base_catalog;
    let card = bad_set_code_catalog
        .cards
        .iter_mut()
        .find(|c| c.spoiler_book_gate <= 4)
        .expect("early card");
    card.set_code = probe.to_ascii_uppercase();
    assert!(matches!(
        state.audit_full_campaign_firewall(&bad_set_code_catalog, &[]),
        Err(CampaignCompleteError::SpoilerAliasLeak { field, .. }) if field == "set_code"
    ));
}
