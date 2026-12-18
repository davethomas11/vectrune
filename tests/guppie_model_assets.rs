use rune_runtime::{
    apps::{guppie::native_models, pixel3d},
    rune_parser::parse_rune,
};

#[test]
fn unchanged_pixel_models_use_the_shared_asset_compiler() {
    let palette = include_str!("../examples/games/pixel-3d/rune_crypt/assets.rune");
    let models = include_str!("../examples/games/pixel-3d/rune_crypt/models.rune");
    let doc = parse_rune(&format!("{palette}\n{models}")).unwrap();
    let compiled = native_models::compile(&doc).unwrap();
    let shared = pixel3d::compile_assets(&doc).unwrap();
    for (name, model) in &compiled {
        let expected: pixel3d::model::BlockModel =
            serde_json::from_value(shared["models"][name].clone()).unwrap();
        assert_eq!(model.blocks.len(), expected.blocks.len(), "{name}");
        for (actual, expected) in model.blocks.iter().zip(expected.blocks) {
            assert_eq!(actual.from, expected.from, "{name}");
            assert_eq!(actual.size, expected.size, "{name}");
            assert_eq!(actual.color, expected.color, "{name}");
        }
    }
    assert_eq!(compiled["world/stairs"].blocks.len(), 4);
}

#[test]
fn unsupported_and_invalid_assets_are_rejected() {
    let palette = "@Palette/test\ncolors = {\"a\":\"#ff0000\"}\n";
    let model = "@Model/cube\npalette = test\nblocks:\n    {\"from\":[0,0,0],\"size\":[1,1,1],\"color\":\"a\"}\n";
    for source in [
        model.replace("palette = test", "palette = test\nglass = [1,1]"),
        model.replace("palette = test", "palette = test\nemissive = \"a\""),
        model.replace("blocks:", "shapes:"),
        model.replace("\"color\":\"a\"", "\"color\":\"a\",\"order\":1001"),
        model.replace("\"color\":\"a\"", "\"color\":\"z\""),
        model.replace("\"size\":[1,1,1]", "\"size\":[0,1,1]"),
        model.replace("palette = test", "palette = missing"),
    ] {
        let doc = parse_rune(&format!("{palette}{source}")).unwrap();
        assert!(native_models::compile(&doc).is_err(), "{source}");
    }
}

#[test]
fn shapes_and_order_are_compiled_by_pixel3d() {
    let source = r##"
@Palette/test
colors = {"a":"#ff0000","b":"#00ff00"}
@Model/mixed
palette = test
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"a","order":5}
    {"from":[-2,-2,0],"size":[4,4,4],"color":"b","order":-1}
shapes:
    {"type":"sphere","center":[0,0,2],"radius":1,"color":"a","order":1}
    {"type":"cylinder","center":[0,0,2],"radius":1,"height":3,"color":"b","order":2}
    {"type":"ramp","from":[0,0,0],"size":[1,2,3],"color":"a","order":3}
"##;
    let doc = parse_rune(source).unwrap();
    let actual = native_models::compile(&doc).unwrap();
    let expected = pixel3d::compile_assets(&doc).unwrap();
    assert_eq!(
        serde_json::to_value(&actual["mixed"]).unwrap(),
        serde_json::to_value(
            serde_json::from_value::<pixel3d::model::BlockModel>(
                expected["models"]["mixed"].clone()
            )
            .unwrap()
        )
        .unwrap()
    );
    assert_eq!(
        actual["mixed"]
            .blocks
            .iter()
            .map(|b| b.order)
            .collect::<Vec<_>>(),
        [-1, 1, 2, 3, 5]
    );
}
